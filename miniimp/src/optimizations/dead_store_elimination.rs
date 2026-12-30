//! This module implements Dead Store Elimination (DSE), an optimization
//! that removes assignments whose values are never used.
//!
//! It relies on Live Variables analysis to identify dead assignments.
//! The analysis is recomputed after each elimination pass until no more
//! assignments can be removed.
//!
//! Dead assignments are replaced with 'Skip', preserving the CFG structure.

use crate::ast::{Prog, collect_arith_vars, collect_bool_vars};
use crate::cf_graph::{BasicStmt, BlockId, CfGraph};
use crate::dataflow::{BlockFacts};
use crate::dataflow::live_variables::live_variables_analysis;

/// Eliminates dead assignments using the results of Live Variables analysis.
///
/// For each basic block, scans its statements in reverse order, starting
/// from the block's 'live_out' set. An assignment 'x := a' is considered
/// dead if 'x' is not live after the assignment. Dead assignments are
/// replaced with 'Skip'; otherwise, the live set is updated by removing
/// 'x' and adding the variables used in 'a'.
///
/// Condition statements are preserved, and their variables are added to
/// the live set. Skip statements do not affect liveness.
///
/// Returns 'true' if at least one assignment was eliminated, 'false' otherwise.
fn dead_store_elimination(cfg: &mut CfGraph, live_analisys: &Vec<BlockFacts<String>>) -> bool {
    assert_eq!(live_analisys.len(), cfg.num_blocks());
    let mut changed = false;

    for i in 0..cfg.num_blocks() {
        // Initialize the live set with the variables live at the block's exit.
        let mut live = live_analisys[i].output.clone();
        // Scan the block's statements in reverse execution order.
        for stmt in cfg.stmts_mut(BlockId(i)).iter_mut().rev() {
            match stmt {
                BasicStmt::Assign(x, expr) => {
                    // If 'x' is live, the assignment must be preserved.
                    if live.remove(x.as_str()){
                        // The assigned value depends on the variables used in the expression,
                        // hence cannot be eliminated
                        collect_arith_vars(expr, &mut live);
                    }
                    else{
                        // The assigned value is never used, so the assignment is dead.
                        *stmt = BasicStmt::Skip;
                        changed = true;
                    }
                }
                BasicStmt::Condition(guard) => {
                    // Variables used in the guard must be live before the condition.
                    collect_bool_vars(guard, &mut live);
                }
                BasicStmt::Skip => {} // Skip statements do not affect the live set.
            }
        }
    }
    changed
}

/// Repeatedly applies Dead Store Elimination until no more assignments can be removed.
///
/// Each iteration recomputes the Live Variables analysis on the updated CFG
/// and uses its results to eliminate dead assignments.
///
/// Returns 'true' if at least one assignment was eliminated, 'false' otherwise.
pub fn optimize_dead_stores(prog: &Prog, cfg: &mut CfGraph) -> bool {
    let mut changed = false;
    loop {
        let live_analysis = live_variables_analysis(prog, cfg); 
        let iteration_changed = dead_store_elimination(cfg, &live_analysis);

        if !iteration_changed {
            break;
        }
        changed = true;
    }
    changed
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{ArithExpr, Cmd};
    use crate::test_utils::*;

    // ---------------------------------------- Helpers ----------------------------------------

    /// Builds both minimal and maximal CFG representations of a program.
    fn both_cfgs(p: &Prog) -> [(&'static str, CfGraph); 2] {
        let minimal = CfGraph::from_ast_minimal(&p.body);
        let maximal = minimal.to_maximal_blocks();
        [("minimal", minimal), ("maximal", maximal)]
    }

    /// Collects the remaining assignments in block and statement order.
    fn assignments(cfg: &CfGraph) -> Vec<(String, ArithExpr)> {
        cfg.blocks()
            .iter()
            .flat_map(|b| &b.stmts)
            .filter_map(|s| match s {
                BasicStmt::Assign(x, e) => Some((x.clone(), e.clone())),
                _ => None,
            })
            .collect()
    }

    /// Returns the number of statements in each basic block.
    fn shape(cfg: &CfGraph) -> Vec<usize> {
        cfg.blocks().iter().map(|b| b.stmts.len()).collect()
    }

    /// Collects all condition statements in the CFG.
    fn conditions(cfg: &CfGraph) -> Vec<BasicStmt> {
        cfg.blocks()
            .iter()
            .flat_map(|b| &b.stmts)
            .filter(|s| matches!(s, BasicStmt::Condition(_)))
            .cloned()
            .collect()
    }

    /// Optimizes both CFG representations and checks the resulting assignments,
    /// CFG structure, preservation of conditions, and idempotence.
    fn check(body: Cmd, changed: bool, expected: &[(&str, ArithExpr)]) {
        let p = prog("out", body);
        let expected: Vec<_> = expected
            .iter()
            .map(|(x, e)| (x.to_string(), e.clone()))
            .collect();

        for (kind, mut cfg) in both_cfgs(&p) {
            let shape_before = shape(&cfg);
            let conditions_before = conditions(&cfg);

            // Check whether the optimization reports the expected result.
            assert_eq!(optimize_dead_stores(&p, &mut cfg), changed, "{}", kind);

            // Check that only the expected assignments remain.
            assert_eq!(assignments(&cfg), expected, "{}", kind);

            // Check that the CFG structure and conditions are preserved.
            assert_eq!(shape(&cfg), shape_before, "{}", kind);
            assert_eq!(conditions(&cfg), conditions_before, "{}", kind);

            // Running the optimization again must not produce further changes.
            assert!(!optimize_dead_stores(&p, &mut cfg), "{kind}: not idempotent");
        }
    }

    /// Builds the assignment chain:
    /// a := 1; b := a + 2; c := b * 3; out := 5
    fn dead_chain() -> Cmd {
        seq(
            assign("a", num(1)),
            seq(
                assign("b", add(var("a"), num(2))),
                seq(assign("c", mul(var("b"), num(3))), assign("out", num(5))),
            ),
        )
    }

    // ---------------------------------------- Tests ----------------------------------------

    #[test]
    fn removes_unused_assignment() {
        // The value assigned to x is never used.
        check(
            seq(assign("x", num(1)), assign("out", num(2))),
            true,
            &[("out", num(2))],
        );
    }

    #[test]
    fn removes_overwritten_assignment() {
        // The first assignment to out is overwritten before its value is used.
        check(
            seq(assign("out", num(1)), assign("out", num(2))),
            true,
            &[("out", num(2))],
        );
    }

    #[test]
    fn removes_dead_self_assignment() {
        // The assignment reads and writes x, but its resulting value is never used.
        check(
            seq(assign("out", num(1)), assign("x", add(var("x"), num(1)))),
            true,
            &[("out", num(1))],
        );
    }

    #[test]
    fn removes_dead_chain() {
        // Removing the final dead assignment makes the preceding assignments dead
        // in subsequent iterations of the optimization.
        check(dead_chain(), true, &[("out", num(5))]);
    }

    #[test]
    fn keeps_used_assignments() {
        // Both assignments must be preserved because a is used to compute out.
        check(
            seq(assign("a", num(1)), assign("out", add(var("a"), var("in")))),
            false,
            &[("a", num(1)), ("out", add(var("a"), var("in")))],
        );
    }

    #[test]
    fn single_pass_depends_on_block_granularity() {
        // Compares the effect of a single DSE pass on minimal and maximal CFGs.
        let p = prog("out", dead_chain());
        for (kind, mut cfg) in both_cfgs(&p) {
            let live = live_variables_analysis(&p, &cfg);
            assert!(dead_store_elimination(&mut cfg, &live), "{kind}");

            let left: Vec<String> = assignments(&cfg).into_iter().map(|(x, _)| x).collect();
            if kind == "minimal" {
                // A single pass removes only the last assignment in the dead chain.
                // The liveness information is not recomputed within the pass.
                assert_eq!(left, ["a", "b", "out"], "{}", kind);
            } else {
                // The reverse scan updates liveness between statements in the block,
                // allowing the entire dead chain to be removed in one pass.
                assert_eq!(left, ["out"], "{}", kind);
            }
        }
    }

    #[test]
    fn removes_chain_across_blocks() {
        // a := 1; if in < 0 then b := a else skip; out := 5
        // The assignment to a becomes dead after the assignment to b is removed.
        check(
            seq(
                assign("a", num(1)),
                seq(
                    if_(lt(var("in"), num(0)), assign("b", var("a")), Cmd::Skip),
                    assign("out", num(5)),
                ),
            ),
            true,
            &[("out", num(5))],
        );
    }

    #[test]
    fn keeps_value_used_in_one_branch() {
        // x must be preserved because it is used in one of the two branches.
        check(
            // x := 1; if in < 0 then out := x else out := 2
            seq(
                assign("x", num(1)),
                if_(lt(var("in"), num(0)), assign("out", var("x")), assign("out", num(2))),
            ),
            false,
            &[("x", num(1)), ("out", var("x")), ("out", num(2))],
        );
    }

    #[test]
    fn removes_value_overwritten_in_both_branches() {
        // The initial value of out is overwritten regardless of which branch executes.
        check(
            // out := 1; if in < 0 then out := 2 else out := 3
            seq(
                assign("out", num(1)),
                if_(lt(var("in"), num(0)), assign("out", num(2)), assign("out", num(3))),
            ),
            true,
            &[("out", num(2)), ("out", num(3))],
        );
    }

    #[test]
    fn keeps_variable_used_only_by_guard() {
        // x must be preserved because it is used in the conditional guard.
        check(
            // x := 10; if x < in then out := 1 else out := 2
            seq(
                assign("x", num(10)),
                if_(lt(var("x"), var("in")), assign("out", num(1)), assign("out", num(2))),
            ),
            false,
            &[("x", num(10)), ("out", num(1)), ("out", num(2))],
        );
    }

    #[test]
    fn removes_dead_assignment_inside_loop() {
        // i := 0; while i < in do (t := i * 2; i := i + 1); out := i
        // The assignment to t is dead, while the assignments to i must be preserved.
        check(
            seq(
                assign("i", num(0)),
                seq(
                    while_(
                        lt(var("i"), var("in")),
                        seq(
                            assign("t", mul(var("i"), num(2))),
                            assign("i", add(var("i"), num(1))),
                        ),
                    ),
                    assign("out", var("i")),
                ),
            ),
            true,
            &[("i", num(0)), ("i", add(var("i"), num(1))), ("out", var("i"))],
        );
    }

    #[test]
    fn keeps_value_used_in_next_iteration() {
        // y is read in the next loop iteration through the loop's back-edge.
        // Its assignments must therefore be preserved.
        check(
            // out := 0; y := 0; while out < in do (out := out + y; y := 1)
            seq(
                assign("out", num(0)),
                seq(
                    assign("y", num(0)),
                    while_(
                        lt(var("out"), var("in")),
                        seq(assign("out", add(var("out"), var("y"))), assign("y", num(1))),
                    ),
                ),
            ),
            false,
            &[
                ("out", num(0)),
                ("y", num(0)),
                ("out", add(var("out"), var("y"))),
                ("y", num(1)),
            ],
        );
    }

    #[test]
    fn keeps_faint_variable_in_loop() {
        // x is only used to compute its next value, so it is live across iterations.
        // This illustrates a limitation of classical liveness analysis:
        // it preserves values needed for future computations even if they do not
        // contribute to any program output.
        check(
            // out := 0; x := 0; while out < in do (x := x + 1; out := out + 1)
            seq(
                assign("out", num(0)),
                seq(
                    assign("x", num(0)),
                    while_(
                        lt(var("out"), var("in")),
                        seq(
                            assign("x", add(var("x"), num(1))),
                            assign("out", add(var("out"), num(1))),
                        ),
                    ),
                ),
            ),
            false,
            &[
                ("out", num(0)),
                ("x", num(0)),
                ("x", add(var("x"), num(1))),
                ("out", add(var("out"), num(1))),
            ],
        );
    }

    #[test]
    fn optimizes_whole_program() {
        // def main with input n output r as
        //   r := 0; i := 0; t := n * n;
        //   while i < n do (r := r + i; t := r * 2; i := i + 1);
        //   if r < 10 then r := r + n else skip
        let p = crate::ast::Prog {
            input: "n".to_string(),
            output: "r".to_string(),
            body: seq(
                assign("r", num(0)),
                seq(
                    assign("i", num(0)),
                    seq(
                        assign("t", mul(var("n"), var("n"))),
                        seq(
                            while_(
                                lt(var("i"), var("n")),
                                seq(
                                    assign("r", add(var("r"), var("i"))),
                                    seq(
                                        assign("t", mul(var("r"), num(2))),
                                        assign("i", add(var("i"), num(1))),
                                    ),
                                ),
                            ),
                            if_(
                                lt(var("r"), num(10)),
                                assign("r", add(var("r"), var("n"))),
                                Cmd::Skip,
                            ),
                        ),
                    ),
                ),
            ),
        };

        // All the assingments are kept except the two of t.
        let expected = [
            ("r".to_string(), num(0)),
            ("i".to_string(), num(0)),
            ("r".to_string(), add(var("r"), var("i"))),
            ("i".to_string(), add(var("i"), num(1))),
            ("r".to_string(), add(var("r"), var("n"))),
        ];

        for (kind, mut cfg) in both_cfgs(&p) {
            assert!(optimize_dead_stores(&p, &mut cfg), "{}", kind);
            assert_eq!(assignments(&cfg), expected, "{}", kind);
            assert!(!optimize_dead_stores(&p, &mut cfg), "{}: non idempotente", kind);
        }
    }


}