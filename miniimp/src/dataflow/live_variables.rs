//! This module implements the Live Variables analysis.
//!
//! It computes the Gen and Kill sets for each basic block and propagates
//! liveness information backward through the control-flow graph until
//! a fixpoint is reached.

use std::collections::HashSet;
use crate::dataflow::{BlockFacts, collect_arith_vars, collect_bool_vars, fixpoint};
use crate::ast::{Prog};
use crate::cf_graph::{CfGraph, BasicBlock, BasicStmt, BlockId};

/// Local use-before-definition and assignment summary for a single basic block.
///
/// Maps to the standard liveness transfer sets:
/// - 'vars_used_before_def' corresponds to Gen.
/// - 'assigned_vars' corresponds to Kill.
struct BlockUseDef{
    vars_used_before_def: HashSet<String>,
    assigned_vars: HashSet<String>,
}

impl BlockUseDef{

    /// Computes the set of variables live at the entry of the block given
    /// the set of variables live at its exit:
    /// live_in = 'vars_used_before_def' union with (live_out \ 'assigned_vars').
    fn compute_live_in(&self, live_out: &HashSet<String>) -> HashSet<String> {
        let mut live_in: HashSet<String> = live_out
            .difference(&self.assigned_vars)
            .cloned()
            .collect();
        live_in.extend(self.vars_used_before_def.iter().cloned());
        live_in
    }
}

/// Returns:
///  - the variables that are used before assign.
///  - the variables assigned.
fn get_used_before_def_and_assigned (b: &BasicBlock) -> BlockUseDef {
    let mut vars_used_before_def : HashSet<String> = HashSet::new();
    let mut vars_assigned : HashSet<String> = HashSet::new();

    for stmt in &b.stmts {
        match stmt {
            BasicStmt::Skip => {}
            BasicStmt::Assign(var, arith_expr) => {
                // take the vars that appear in 'expr'
                let mut vars_in_expr : HashSet<String> = HashSet::new();
                collect_arith_vars(arith_expr, &mut vars_in_expr);
                // the vars read before assigned are the ones that appear in expr minus the vars already assigned
                vars_used_before_def.extend(vars_in_expr.difference(&vars_assigned).cloned());
                // update assigned vars
                vars_assigned.insert(var.to_string());
            }
            BasicStmt::Condition(bool_expr) => {
                // take the vars that appear in 'expr'
                let mut vars_in_expr : HashSet<String> = HashSet::new();
                collect_bool_vars(bool_expr, &mut vars_in_expr);
                // the vars read before assigned are the ones that appear in expr minus the vars already assigned
                vars_used_before_def.extend(vars_in_expr.difference(&vars_assigned).cloned());
            }
        }
    }

    BlockUseDef {
        vars_used_before_def: vars_used_before_def,
        assigned_vars: vars_assigned,
    }
}

/// Computes the 'live_out' set of a block as the union of the
/// entry liveness sets ('input') of all its CFG successors.
fn compute_live_out(successors: &[BlockId], block_facts: &[BlockFacts<String>])-> HashSet<String> {
    let mut live_out: HashSet<String> = HashSet::new();
    for succ in successors {
        live_out.extend(block_facts[succ.0].input.iter().cloned());
    }
    live_out
}

/// Runs a backward may-analysis to compute live variables at the entry and
/// exit of every basic block in 'cf_graph' until a fixpoint is reached.
///
/// Returns the 'live_in' and 'live_out' sets for each block.
pub fn live_variables_analysis(prog: &Prog, cf_graph: &CfGraph) -> Vec<BlockFacts<String>> {
    let use_def_blocks : Vec<BlockUseDef> = (0..cf_graph.num_blocks())
        .map(|i| get_used_before_def_and_assigned(cf_graph.block(BlockId(i))))
        .collect();

    // Initialize 'result' with empty BlockFacts
    let mut result: Vec<BlockFacts<String>> = (0..cf_graph.num_blocks())
        .map(|_| BlockFacts::new())
        .collect();

    let out_id = cf_graph.exit().0;
    result[out_id].output.insert(prog.output.clone());
    result[out_id].input = use_def_blocks[out_id].compute_live_in(&result[out_id].output);


    let n = result.len();
    // step closure for live variable analysis
    let live_var_step = |b:BlockId, facts: &[BlockFacts<String>]| {
        let live_out = compute_live_out(cf_graph.successors(b), facts);
        let live_in = use_def_blocks[b.0].compute_live_in(&live_out);
        (live_in, live_out)
    };
    // computing fixpoint. Note that live variable analysis is a backward
    // analysis for this reason .rev() is used
    fixpoint(&mut result, cf_graph.exit(), (0..n).rev(), live_var_step);

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::*;
    use crate::cf_graph::{BasicBlock, BasicStmt, BlockId, CfGraph};
    use crate::test_utils::*;


    // ---------- analysis helpers ----------

    /// Returns a set starting from a sequence of strings
    fn set(vars: &[&str]) -> HashSet<String> {
        vars.iter().map(|v| v.to_string()).collect()
    }

    /// Build the minimal cfg from a program and compute the live variable analysis.
    /// Returns the minimal cfg and the result of the live variable analysis.
    fn minimal(p: &Prog) -> (CfGraph, Vec<BlockFacts<String>>) {
        let cfg = CfGraph::from_ast_minimal(&p.body);
        let facts = live_variables_analysis(p, &cfg);
        (cfg, facts)
    }

    /// Build the maximal cfg from a program and compute the live variable analysis.
    /// Returns the maximal cfg and the result of the live variable analysis.
    fn maximal(p: &Prog) -> (CfGraph, Vec<BlockFacts<String>>) {
        let cfg = CfGraph::from_ast_minimal(&p.body).to_maximal_blocks();
        let facts = live_variables_analysis(p, &cfg);
        (cfg, facts)
    }

    /// First block containing a statement that satisfies 'pred'.
    fn find(cfg: &CfGraph, pred: impl Fn(&BasicStmt) -> bool) -> usize {
        cfg.blocks()
            .iter()
            .position(|b| b.stmts.iter().any(|s| pred(s)))
            .expect("block not found")
    }

    fn def_of(cfg: &CfGraph, x: &str) -> usize {
        find(cfg, |s| matches!(s, BasicStmt::Assign(v, _) if v == x))
    }

    fn condition(cfg: &CfGraph) -> usize {
        find(cfg, |s| matches!(s, BasicStmt::Condition(_)))
    }

    #[track_caller]
    fn assert_facts(facts: &BlockFacts<String>, live_in: &[&str], live_out: &[&str]) {
        assert_eq!(facts.input, set(live_in), "wrong live_in");
        assert_eq!(facts.output, set(live_out), "wrong live_out");
    }

    /// Checks the live_in of the program entry with both kinds of blocks.
    #[track_caller]
    fn assert_entry(p: &Prog, expected: &[&str]) {
        for (cfg, facts) in [minimal(p), maximal(p)] {
            assert_eq!(facts.len(), cfg.num_blocks());
            assert_eq!(facts[cfg.entry().0].input, set(expected));
        }
    }

    // ---------- Gen / Kill of a single block ----------

    fn summary(stmts: Vec<BasicStmt>) -> BlockUseDef {
        let mut block = BasicBlock::new();
        for s in stmts {
            block.add_stmt(s);
        }
        get_used_before_def_and_assigned(&block)
    }

    fn st(x: &str, e: ArithExpr) -> BasicStmt { BasicStmt::Assign(x.to_string(), e) }

    #[track_caller]
    fn assert_summary(s: BlockUseDef, gen_set: &[&str], kill: &[&str]) {
        assert_eq!(s.vars_used_before_def, set(gen_set), "wrong Gen");
        assert_eq!(s.assigned_vars, set(kill), "wrong Kill");
    }

    #[test]
    fn summary_empty_and_skip() {
        assert_summary(summary(vec![]), &[], &[]);
        assert_summary(summary(vec![BasicStmt::Skip]), &[], &[]);
    }

    #[test]
    fn summary_self_assignment_is_in_gen_and_kill() {
        assert_summary(summary(vec![st("x", add(var("x"), num(1)))]), &["x"], &["x"]);
    }

    #[test]
    fn summary_definition_hides_later_uses() {
        let s = summary(vec![st("x", num(1)), st("y", var("x"))]);
        assert_summary(s, &[], &["x", "y"]);
    }

    #[test]
    fn summary_later_definition_does_not_hide_earlier_use() {
        let s = summary(vec![st("y", var("x")), st("x", num(1))]);
        assert_summary(s, &["x"], &["x", "y"]);
    }

    #[test]
    fn summary_condition_uses_but_does_not_define() {
        let s = summary(vec![BasicStmt::Condition(lt(var("a"), var("b")))]);
        assert_summary(s, &["a", "b"], &[]);
    }

    #[test]
    fn summary_condition_after_definition() {
        let s = summary(vec![st("a", num(1)), BasicStmt::Condition(lt(var("a"), var("b")))]);
        assert_summary(s, &["b"], &["a"]);
    }

    // ---------- transfer function and meet ----------

    #[test]
    fn transfer_function_is_gen_union_out_minus_kill() {
        let s = BlockUseDef {
            vars_used_before_def: set(&["a", "x"]),
            assigned_vars: set(&["x", "y"]),
        };
        let out = set(&["y", "z"]);
        assert_eq!(s.compute_live_in(&out), set(&["a", "x", "z"]));
        assert_eq!(out, set(&["y", "z"]));
    }

    #[test]
    fn live_out_is_union_of_successors() {
        let mut facts: Vec<BlockFacts<String>> = (0..3).map(|_| BlockFacts::new()).collect();
        facts[1].input = set(&["a", "b"]);
        facts[2].input = set(&["b", "c"]);
        assert_eq!(compute_live_out(&[BlockId(1), BlockId(2)], &facts), set(&["a", "b", "c"]));
        assert_eq!(compute_live_out(&[], &facts), set(&[]));
    }

    // ---------- exit block ----------

    #[test]
    fn output_is_live_through_skip() {
        let p = prog("y", Cmd::Skip);
        for (cfg, facts) in [minimal(&p), maximal(&p)] {
            assert_facts(&facts[cfg.exit().0], &["y"], &["y"]);
            assert_facts(&facts[cfg.entry().0], &["y"], &["y"]);
        }
    }

    #[test]
    fn exit_defining_output_does_not_need_it_on_entry() {
        let p = prog("y", assign("y", num(1)));
        let (cfg, facts) = minimal(&p);
        assert_facts(&facts[cfg.exit().0], &[], &["y"]);
        assert_entry(&p, &[]);
    }

    #[test]
    fn exit_reading_and_defining_output() {
        let p = prog("y", assign("y", add(var("y"), num(1))));
        let (cfg, facts) = minimal(&p);
        assert_facts(&facts[cfg.exit().0], &["y"], &["y"]);
    }

    #[test]
    fn output_never_assigned_stays_live() {
        let p = prog("y", assign("z", num(1)));
        let (cfg, facts) = minimal(&p);
        assert_facts(&facts[cfg.exit().0], &["y"], &["y"]);
        assert_entry(&p, &["y"]);
    }

    // ---------- straight-line code ----------

    #[test]
    fn all_arithmetic_operators_are_visited() {
        let e = mul(add(var("a"), var("b")), sub(var("c"), var("d")));
        assert_entry(&prog("y", assign("y", e)), &["a", "b", "c", "d"]);
    }

    #[test]
    fn example_sequence() {
        // y := 0; x := x + 1; z := x + y
        let p = prog("z", seq(
            seq(assign("y", num(0)), assign("x", add(var("x"), num(1)))),
            assign("z", add(var("x"), var("y"))),
        ));

        let (cfg, facts) = minimal(&p);
        assert_facts(&facts[def_of(&cfg, "y")], &["x"], &["x", "y"]);
        assert_facts(&facts[def_of(&cfg, "x")], &["x", "y"], &["x", "y"]);
        assert_facts(&facts[def_of(&cfg, "z")], &["x", "y"], &["z"]);

        let (cfg, facts) = maximal(&p);
        assert_facts(&facts[cfg.exit().0], &["x"], &["z"]);
        assert_entry(&p, &["x"]);
    }

    #[test]
    fn dead_store_still_uses_its_operands() {
        // x := a; x := b; y := x
        // Plain liveness (not strong liveness): 'a' is live even if x := a is useless.
        let p = prog("y", seq(seq(assign("x", var("a")), assign("x", var("b"))), assign("y", var("x"))));
        assert_entry(&p, &["a", "b"]);
    }

    // ---------- conditionals ----------

    #[test]
    fn if_merges_the_uses_of_both_branches() {
        let p = prog("y", if_(lt(var("c"), num(0)), assign("y", var("a")), assign("y", var("b"))));
        let (cfg, facts) = minimal(&p);
        let cond = condition(&cfg);
        assert_facts(&facts[cond], &["a", "b", "c"], &["a", "b"]);
        let succ = cfg.successors(BlockId(cond));
        assert_facts(&facts[succ[0].0], &["a"], &["y"]);
        assert_facts(&facts[succ[1].0], &["b"], &["y"]);
        assert_facts(&facts[cfg.exit().0], &["y"], &["y"]);
        assert_entry(&p, &["a", "b", "c"]);
    }

    #[test]
    fn output_defined_in_one_branch_only_is_live_before_if() {
        let p = prog("y", if_(lt(var("c"), num(0)), assign("y", num(1)), Cmd::Skip));
        assert_entry(&p, &["c", "y"]);
    }

    #[test]
    fn nested_boolean_operators_are_visited() {
        let guard = and(not(lt(var("a"), var("b"))), lt(var("c"), var("d")));
        let p = prog("y", if_(guard, assign("y", num(1)), assign("y", num(2))));
        assert_entry(&p, &["a", "b", "c", "d"]);
    }

    #[test]
    fn condition_merged_with_previous_definition() {
        // a := 1; if a < b then y := 1 else y := 2
        let p = prog("y", seq(
            assign("a", num(1)),
            if_(lt(var("a"), var("b")), assign("y", num(1)), assign("y", num(2))),
        ));
        let (cfg, facts) = maximal(&p);
        assert_facts(&facts[condition(&cfg)], &["b"], &[]);
        assert_entry(&p, &["b"]);
    }

    // ---------- loops ----------

    fn sum_loop() -> Prog {
        // while i < n do (s := s + i; i := i + 1)
        prog("s", while_(lt(var("i"), var("n")), seq(
            assign("s", add(var("s"), var("i"))),
            assign("i", add(var("i"), num(1))),
        )))
    }

    #[test]
    fn loop_carried_variables_are_live_everywhere_in_the_loop() {
        let p = sum_loop();
        let (cfg, facts) = minimal(&p);
        let all = ["i", "n", "s"];
        assert_facts(&facts[condition(&cfg)], &all, &all);
        assert_facts(&facts[def_of(&cfg, "s")], &all, &all);
        assert_facts(&facts[def_of(&cfg, "i")], &all, &all);
        assert_facts(&facts[cfg.exit().0], &["s"], &["s"]);
        assert_entry(&p, &all);
    }

    fn back_edge_loop() -> Prog {
        // while i < n do (y := t; t := 1)
        prog("y", while_(lt(var("i"), var("n")), seq(assign("y", var("t")), assign("t", num(1)))))
    }

    #[test]
    fn liveness_flows_through_the_back_edge() {
        let p = back_edge_loop();
        let (cfg, facts) = minimal(&p);
        assert_facts(&facts[def_of(&cfg, "y")], &["i", "n", "t"], &["i", "n", "y"]);
        assert_facts(&facts[def_of(&cfg, "t")], &["i", "n", "y"], &["i", "n", "t", "y"]);

        let (cfg, facts) = maximal(&p);
        assert_facts(&facts[def_of(&cfg, "t")], &["i", "n", "t"], &["i", "n", "t", "y"]);
        assert_entry(&p, &["i", "n", "t", "y"]);
    }

    #[test]
    fn fixpoint_is_the_least_one() {
        // Only the output may appear: nothing else is ever read.
        for body in [Cmd::Skip, assign("x", num(1))] {
            let p = prog("y", while_(BoolExpr::True, body));
            for (_, facts) in [minimal(&p), maximal(&p)] {
                for f in facts {
                    assert!(f.input.is_subset(&set(&["y"])));
                    assert!(f.output.is_subset(&set(&["y"])));
                }
            }
        }
    }

    fn nested_loops() -> Prog {
        // while i < n do (j := 0; (while j < m do (s := s + j; j := j + 1)); i := i + 1)
        let inner = while_(lt(var("j"), var("m")), seq(
            assign("s", add(var("s"), var("j"))),
            assign("j", add(var("j"), num(1))),
        ));
        prog("s", while_(lt(var("i"), var("n")), seq(
            seq(assign("j", num(0)), inner),
            assign("i", add(var("i"), num(1))),
        )))
    }

    #[test]
    fn nested_loops_reach_a_fixpoint() {
        assert_entry(&nested_loops(), &["i", "m", "n", "s"]);
    }

    fn if_in_loop() -> Prog {
        // while i < n do ((if i < k then r := a else r := b); i := i + 1)
        prog("r", while_(lt(var("i"), var("n")), seq(
            if_(lt(var("i"), var("k")), assign("r", var("a")), assign("r", var("b"))),
            assign("i", add(var("i"), num(1))),
        )))
    }

    #[test]
    fn if_inside_loop_that_may_not_run() {
        assert_entry(&if_in_loop(), &["a", "b", "i", "k", "n", "r"]);
    }

    // ---------- the dataflow equations hold on every block ----------
    #[test]
    fn equations_hold_on_every_block() {
        for p in [sum_loop(), back_edge_loop(), nested_loops(), if_in_loop()] {
            for (cfg, facts) in [minimal(&p), maximal(&p)] {
                for (i, block) in cfg.blocks().iter().enumerate() {
                    let expected_out = if BlockId(i) == cfg.exit() {
                        HashSet::from([p.output.clone()])
                    } else {
                        compute_live_out(cfg.successors(BlockId(i)), &facts)
                    };
                    assert_eq!(facts[i].output, expected_out, "live_out of block {i}");
                    let expected_in = get_used_before_def_and_assigned(block).compute_live_in(&facts[i].output);
                    assert_eq!(facts[i].input, expected_in, "live_in of block {i}");
                }
            }
        }
    }
}