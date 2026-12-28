//! This module implements the Defined Variables analysis.
//!
//! It computes the variables guaranteed to have been assigned at each
//! program point by propagating information forward through the control-flow
//! graph until a fixpoint is reached. It also identifies variables that
//! may be used before being defined.

use crate::dataflow::{BlockFacts, fixpoint};
use crate::ast::{Prog};
use crate::cf_graph::{CfGraph, BasicBlock, BasicStmt, BlockId};

use std::collections::HashSet;

/// Returns the variables that are defined (i.e. Assign) within the block 'b'.
fn defined_vars_in_block (b: &BasicBlock) -> HashSet<String> {
    let mut vars : HashSet<String> = HashSet::new();

    for stmt in &b.stmts {
        match stmt {
            BasicStmt::Assign(var, _expr) => {
                vars.insert(var.to_string());
            }
            _ => {}
        }
    }
    vars
}

/// Returns the intersection of the output sets of the predecessors.
fn intersect_pred_outputs(result: &[BlockFacts<String>], preds: &[BlockId]) -> HashSet<String> {
    let mut iter = preds.iter();
    let Some(first) = iter.next() else {
        return HashSet::new();
    };

    let mut new_input = result[first.0].output.clone();
    // compute the intersection between the output set of each predecessor (first one excluded)
    for pred in iter {
        // keeps only the variable contained in pred_out
        new_input.retain(|var| result[pred.0].output.contains(var));
    }
    new_input
}

/// Computes the forward defined variables analysis on 'cf_graph'.
///
/// Iterates over the CFG until a fixpoint is reached: each block's input set is the
/// intersection of its predecessors' outputs, and its output set adds the variables
/// assigned inside the block. The entry block starts with '{prog.input}' and stays fixed;
/// all other blocks start from the full set of variables.
pub fn defined_variable_analysis(prog: &Prog, cf_graph: &CfGraph) -> Vec<BlockFacts<String>> {
    // Compute the set of variables defined (i.e. Assign) in each CFG block.
    let gen_sets: Vec<HashSet<String>> = (0..cf_graph.num_blocks())
        .map(|i| defined_vars_in_block(cf_graph.block(BlockId(i))))
        .collect();

    // Build the universe as the union of all per-block `gen` sets plus program input.
    let mut universe: HashSet<String> = HashSet::new();
    for gen_set in &gen_sets {
        universe.extend(gen_set.iter().cloned());
    }
    universe.insert(prog.input.clone());

    // Initialize 'result' with empty BlockFacts
    let mut result: Vec<BlockFacts<String>> = (0..cf_graph.num_blocks())
        .map(|_| BlockFacts::new())
        .collect();

    // Entry: input = {program input}, output = 'input' joined 'Gen(entry)'
    let entry_id = cf_graph.entry().0;
    result[entry_id].input.insert(prog.input.clone());
    let mut entry_out = result[entry_id].input.clone();
    entry_out.extend(gen_sets[entry_id].iter().cloned());
    result[entry_id].output = entry_out;

    // All the other blocks start from the universe set
    for i in 0..result.len() {
        if i == entry_id {
            continue;
        }
        result[i].input = universe.clone();
        result[i].output = universe.clone();
    }

    let n = result.len();
    // step closure for defined variable analysis
    let def_var_step = |b: BlockId, facts: &[BlockFacts<String>]| {
        let def_input = intersect_pred_outputs(facts, cf_graph.predecessors(b));
        let mut def_output = def_input.clone();
        def_output.extend(gen_sets[b.0].iter().cloned());
        (def_input, def_output)
    };
    // computing fixpoint
    fixpoint(&mut result, cf_graph.entry(),0..n, def_var_step);

    result
}



#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{BoolExpr, Cmd};
    use crate::test_utils::*;

    // ---------- helpers ----------

    /// 'x := 1': here only the assigned variable matters.
    fn def(x: &str) -> Cmd {
        assign(x, num(1))
    }

    /// 'if true then c1 else c2': the guard is irrelevant to this analysis.
    fn branch(c1: Cmd, c2: Cmd) -> Cmd {
        if_(BoolExpr::True, c1, c2)
    }

    /// 'while true do body'
    fn repeat(body: Cmd) -> Cmd {
        while_(BoolExpr::True, body)
    }

    /// Builds the minimal CFG and runs the analysis ("in" input, "out" output).
    fn analyze(body: Cmd) -> (CfGraph, Vec<BlockFacts<String>>) {
        let cfg = CfGraph::from_ast_minimal(&body);
        let facts = defined_variable_analysis(&prog("out", body), &cfg);
        (cfg, facts)
    }

    /// Returns the first block whose first statement assigns 'x'.
    fn block_assigning(cfg: &CfGraph, x: &str) -> BlockId {
        (0..cfg.num_blocks())
            .map(BlockId)
            .find(|&b| matches!(&cfg.block(b).stmts[0], BasicStmt::Assign(v, _) if v == x))
            .expect("no block assigns the variable")
    }

    // ---------- straight-line code ----------

    #[test]
    fn skip_defines_only_the_input() {
        let (cfg, facts) = analyze(Cmd::Skip);
        assert_eq!(facts[cfg.entry().0].input, set(&["in"]));
        assert_eq!(facts[cfg.exit().0].output, set(&["in"]));
    }

    #[test]
    fn sequence_accumulates_definitions() {
        let (cfg, facts) = analyze(seq(def("x"), def("y")));
        let y = block_assigning(&cfg, "y");
        assert_eq!(facts[y.0].input, set(&["in", "x"]));
        assert_eq!(facts[y.0].output, set(&["in", "x", "y"]));
    }

    #[test]
    fn reassigning_the_input_adds_nothing() {
        let (cfg, facts) = analyze(def("in"));
        assert_eq!(facts[cfg.exit().0].output, set(&["in"]));
    }

    // ---------- if ----------

    #[test]
    fn variable_defined_in_both_branches_survives_the_join() {
        let (cfg, facts) = analyze(branch(def("x"), def("x")));
        assert_eq!(facts[cfg.exit().0].output, set(&["in", "x"]));
    }

    #[test]
    fn variable_defined_in_one_branch_is_dropped_at_the_join() {
        let (cfg, facts) = analyze(branch(seq(def("x"), def("y")), def("x")));
        assert_eq!(facts[cfg.exit().0].output, set(&["in", "x"]));
    }

    // ---------- while ----------

    #[test]
    fn loop_body_definitions_are_not_guaranteed_after_the_loop() {
        let (cfg, facts) = analyze(seq(def("y"), repeat(def("x"))));
        assert_eq!(facts[cfg.exit().0].output, set(&["in", "y"]));
    }

    // Fails if the blocks are initialized with the empty set
    #[test]
    fn definition_before_the_loop_survives_the_back_edge() {
        let (cfg, facts) = analyze(seq(def("x"), repeat(Cmd::Skip)));
        assert_eq!(facts[cfg.exit().0].output, set(&["in", "x"]));
    }

    #[test]
    fn definitions_propagate_inside_the_loop_body() {
        let (cfg, facts) = analyze(repeat(seq(def("x"), def("y"))));
        let x = block_assigning(&cfg, "x");
        let y = block_assigning(&cfg, "y");
        assert_eq!(facts[x.0].input, set(&["in"]));
        assert_eq!(facts[y.0].input, set(&["in", "x"]));
    }

    #[test]
    fn nested_loops() {
        let (cfg, facts) = analyze(repeat(seq(def("x"), repeat(def("y")))));
        let y = block_assigning(&cfg, "y");
        assert_eq!(facts[y.0].input, set(&["in", "x"]));
        assert_eq!(facts[cfg.exit().0].output, set(&["in"]));
    }

    // ---------- minimal vs maximal ----------

    #[test]
    fn minimal_and_maximal_cfg_agree_at_the_exit() {
        let body = seq(
            seq(def("a"), def("b")),
            repeat(branch(seq(def("x"), def("y")), def("x"))),
        );
        let minimal = CfGraph::from_ast_minimal(&body);
        let maximal = minimal.to_maximal_blocks();
        let program = prog("out", body);

        let expected = set(&["in", "a", "b"]);
        for cfg in [minimal, maximal] {
            let facts = defined_variable_analysis(&program, &cfg);
            assert_eq!(facts[cfg.exit().0].output, expected);
        }
    }

}