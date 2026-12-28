//! This module implements the Reaching Definitions analysis.
//!
//! It collects variable definitions, computes the Gen and Kill sets for
//! each basic block, and iteratively propagates reaching definitions
//! through the control-flow graph until a fixpoint is reached.

use std::collections::{HashMap, HashSet};
use crate::dataflow::{BlockFacts, fixpoint};
use crate::ast::{Prog};
use crate::cf_graph::{CfGraph, BasicStmt, BlockId};

/// Origin of a variable definition in the reaching-definitions analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DefSite{
    Input, // The implicit initial definition of the input variable
    StmtCoordinates {
        block_id: BlockId, // Identifier of the basic block (either minimal or maximal) containing the assignment.
        stmts_id: usize // Index within 'BasicBlock::stmts' for O(1) lookup.
    }
}

/// Identifies a variable assignment (definition) within the control-flow graph.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VarAssignment{
    pub(crate) name: String, // Name of the assigned variable.
    pub(crate) origin: DefSite // Where this definition originates (program entry or CFG statement).
}

pub type DefId = usize;

/// Definition tables collected from the CFG for reaching-definitions analysis.
struct CollectedDefs {
    defs: Vec<VarAssignment>,                   // Single owned storage of all definitions, indexed by 'DefId'.
    gen_by_block: Vec<HashSet<DefId>>,          // Definitions generated (and surviving to block exit) per basic block, indexed by 'BlockId.0'.
    kill_by_block: Vec<HashSet<DefId>>,         // Definitions invalidated by each block, indexed by 'BlockId.0'.
    input_def: DefId,                           // Index of the synthetic initial definition for the program input variable.
}

/// Result of the reaching-definitions analysis.
pub struct ReachingDefs {
    pub(crate) defs: Vec<VarAssignment>, // All definitions, indexed by 'DefId'.
    pub(crate) blocks: Vec<BlockFacts<DefId>>, // IN and OUT sets, indexed by 'BlockId.0'.
    pub(crate) input_def: DefId,                           // Index of the synthetic initial definition for the program input variable.
}

/// Collects every definition and computes the Gen and Kill sets of each block.
///
/// Definitions are numbered in order of collection: first the synthetic one for
/// 'input_var' (origin 'DefSite::Input'), then one for each assignment, scanning
/// blocks by 'BlockId' and statements in order.
///
/// Gen(b) holds the last definition in 'b' of each variable assigned there.
/// Kill(b) holds every other definition of those variables, from any block,
/// including the input one and the earlier ones in 'b' itself.
fn collect_defs(cf_graph: &CfGraph, input_var: &str) -> CollectedDefs {
    let mut defs = Vec::new();
    let mut by_var: HashMap<String, HashSet<DefId>> = HashMap::new(); // Maps each variable name to all definitions that assign to it (used to compute kill).
    let mut gen_by_block = Vec::with_capacity(cf_graph.num_blocks());

    // manage the input var.
    let input_def = defs.len();
    defs.push(VarAssignment { name: input_var.to_string(), origin: DefSite::Input });
    by_var.entry(input_var.to_string()).or_default().insert(input_def);

    // scan the blocks of the cfg.
    for i in 0..cf_graph.num_blocks() {
        let block_id = BlockId(i);
        // Last definition of each variable in the current block.
        let mut last: HashMap<&str, DefId> = HashMap::new();
        // scan the stmts of the current block
        for (stmts_id, stmt) in cf_graph.block(block_id).stmts.iter().enumerate() {
            if let BasicStmt::Assign(name, _) = stmt {
                let id = defs.len();
                // store the definition
                defs.push(VarAssignment {
                    name: name.clone(),
                    origin: DefSite::StmtCoordinates { block_id, stmts_id },
                });
                by_var.entry(name.clone()).or_default().insert(id);
                last.insert(name.as_str(), id);
            }
        }
        gen_by_block.push(last.into_values().collect());
    }

    let kill_by_block = compute_kill_sets(&defs, &by_var, &gen_by_block);

    CollectedDefs { defs, gen_by_block, kill_by_block, input_def }
}

/// Compute the kill(b) sets for each block of the cfg.
///
/// Example: if 'b' assign 'x', every other definition of 'x', wherever it is (in the preceding blocks or in the subsequent blocks),
/// it ends up in Kill(b).
fn compute_kill_sets(defs: &[VarAssignment], by_var: &HashMap<String, HashSet<DefId>>, gen_by_block: &[HashSet<DefId>],) -> Vec<HashSet<DefId>> {
    gen_by_block
        .iter()
        .map(|gen_set| {
            gen_set
                .iter()
                .flat_map(|&id| by_var[&defs[id].name].iter().copied())
                .filter(|id| !gen_set.contains(id))
                .collect()
        })
        .collect()
}

/// Reach_in(b): union of the OUT sets of all predecessors.
fn compute_reach_in(preds: &[BlockId], blocks: &[BlockFacts<DefId>]) -> HashSet<DefId> {
    preds
        .iter()
        .flat_map(|p| blocks[p.0].output.iter().copied())
        .collect()
}

/// Reach_out(b) = Gen(b) ∪ (Reach_in(b) \ Kill(b))
fn compute_reach_out(reach_in: &HashSet<DefId>, gen_set: &HashSet<DefId>, kill_set: &HashSet<DefId>) -> HashSet<DefId> {
    let mut out = gen_set.clone();
    out.extend(reach_in.difference(kill_set).copied());
    out
}

/// Performs a Reaching Definitions analysis on the given control-flow graph.
/// Initializes the entry block and iteratively computes the 'input' and
/// 'output' sets of each block until a fixpoint is reached.
pub fn reaching_def_analysis (prog: &Prog, cf_graph: &CfGraph) -> ReachingDefs {
    let info = collect_defs(cf_graph, &prog.input);
    // store for each block the current reach_in e reach_out
    let mut result : Vec<BlockFacts<DefId>> = (0..cf_graph.num_blocks())
        .map(|_| BlockFacts::new())
        .collect();

    // Entry: input = {program input}, output computed
    let entry_id = cf_graph.entry().0;
    result[entry_id].input.insert(info.input_def);
    result[entry_id].output = compute_reach_out(
        &result[entry_id].input,
        &info.gen_by_block[entry_id],
        &info.kill_by_block[entry_id],
    );

    let n = result.len();
    // step closure for reach defs analysis
    let reach_defs_step = |b: BlockId, facts: &[BlockFacts<DefId>]| {
        let input = compute_reach_in(cf_graph.predecessors(b), facts);
        let output = compute_reach_out(&input, &info.gen_by_block[b.0], &info.kill_by_block[b.0]);
        (input, output)
    };
    fixpoint(&mut result, cf_graph.entry(), 0..n, reach_defs_step);

    ReachingDefs {defs: info.defs, blocks: result, input_def: info.input_def}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::*;
    use crate::cf_graph::{BasicBlock, BasicStmt, BlockId, CfGraph};
    use crate::test_utils::*;

    // ---------- local helpers ----------

    /// x := x + 1
    fn incr(x: &str) -> Cmd {
        assign(x, add(var(x), num(1)))
    }

    /// in < k: a different 'k' gives a distinguishable condition block.
    fn guard(k: i64) -> BoolExpr {
        lt(var("in"), num(k))
    }

    // ---------- analysis helpers ----------

    /// Runs the analysis on 'body'; the input variable is "in" (see 'prog').
    fn analyze(body: Cmd, maximal: bool) -> (CfGraph, ReachingDefs) {
        let prog = prog("out", body);
        let minimal = CfGraph::from_ast_minimal(&prog.body);
        let cfg = if maximal { minimal.to_maximal_blocks() } else { minimal };
        let rd = reaching_def_analysis(&prog, &cfg);
        (cfg, rd)
    }

    /// Readable label of a definition, independent from block numbering:
    /// "in=input" (program input), "x=3" (constant), "x=expr" (any other expression).
    fn label(cfg: &CfGraph, def: &VarAssignment) -> String {
        match def.origin {
            DefSite::Input => format!("{}=input", def.name),
            DefSite::StmtCoordinates { block_id, stmts_id } => {
                match &cfg.block(block_id).stmts[stmts_id] {
                    BasicStmt::Assign(name, ArithExpr::Num(k)) => format!("{name}={k}"),
                    BasicStmt::Assign(name, _) => format!("{name}=expr"),
                    other => panic!("definition points to a non-assignment: {other:?}"),
                }
            }
        }
    }

    fn labels(cfg: &CfGraph, rd: &ReachingDefs, ids: &HashSet<DefId>) -> HashSet<String> {
        ids.iter().map(|&id| label(cfg, &rd.defs[id])).collect()
    }

    fn in_of(cfg: &CfGraph, rd: &ReachingDefs, b: BlockId) -> HashSet<String> {
        labels(cfg, rd, &rd.blocks[b.0].input)
    }

    fn out_of(cfg: &CfGraph, rd: &ReachingDefs, b: BlockId) -> HashSet<String> {
        labels(cfg, rd, &rd.blocks[b.0].output)
    }

    fn find_block(cfg: &CfGraph, pred: impl Fn(&BasicStmt) -> bool) -> BlockId {
        (0..cfg.num_blocks())
            .map(BlockId)
            .find(|&b| cfg.block(b).stmts.iter().any(&pred))
            .expect("no block matches")
    }

    /// Block containing the assignment 'x := k'.
    fn assign_block(cfg: &CfGraph, x: &str, k: i64) -> BlockId {
        find_block(cfg, |s| {
            matches!(s, BasicStmt::Assign(name, ArithExpr::Num(v)) if name == x && *v == k)
        })
    }

    /// Block containing the condition 'in < k'.
    fn cond_block(cfg: &CfGraph, k: i64) -> BlockId {
        let wanted = BasicStmt::Condition(guard(k));
        find_block(cfg, |s| *s == wanted)
    }

    /// Programs with different shapes, used by the property-like tests.
    fn sample_programs() -> Vec<Cmd> {
        vec![
            Cmd::Skip,
            seq(assign("x", num(1)), assign("x", num(2))),
            seq(assign("in", num(1)), incr("in")),
            seq(
                if_(guard(0), assign("x", num(1)), assign("y", num(2))),
                assign("z", num(3)),
            ),
            seq(assign("x", num(0)), while_(guard(10), incr("x"))),
            seq(
                assign("x", num(0)),
                while_(
                    guard(1),
                    seq(assign("y", num(1)), while_(guard(2), assign("x", num(2)))),
                ),
            ),
            while_(
                guard(1),
                if_(guard(2), assign("x", num(1)), seq(assign("x", num(2)), assign("in", num(3)))),
            ),
        ]
    }

    // ---------- compute_reach_in / compute_reach_out ----------

    #[test]
    fn reach_in_without_predecessors_is_empty() {
        let blocks: Vec<BlockFacts<DefId>> = vec![BlockFacts::new()];
        assert!(compute_reach_in(&[], &blocks).is_empty());
    }

    #[test]
    fn reach_in_is_union_of_predecessors_out_only() {
        let mut blocks: Vec<BlockFacts<DefId>> = (0..3).map(|_| BlockFacts::new()).collect();
        blocks[0].output = HashSet::from([0, 1]);
        blocks[1].output = HashSet::from([1, 2]);
        blocks[2].output = HashSet::from([3]); // not a predecessor
        blocks[0].input = HashSet::from([9]); // IN sets must be ignored

        let reach_in = compute_reach_in(&[BlockId(0), BlockId(1)], &blocks);
        assert_eq!(reach_in, HashSet::from([0, 1, 2]));
    }

    #[test]
    fn reach_out_removes_killed_and_adds_generated() {
        let out = compute_reach_out(
            &HashSet::from([1, 2]),
            &HashSet::from([3]),
            &HashSet::from([1]),
        );
        assert_eq!(out, HashSet::from([2, 3]));
    }

    #[test]
    fn reach_out_gen_wins_over_kill() {
        let out = compute_reach_out(
            &HashSet::from([1]),
            &HashSet::from([1]),
            &HashSet::from([1]),
        );
        assert_eq!(out, HashSet::from([1]));
    }

    // ---------- compute_kill_sets ----------

    #[test]
    fn kill_contains_every_other_definition_of_generated_variables() {
        let def = |name: &str| VarAssignment {
            name: name.to_string(),
            origin: DefSite::Input, // irrelevant for kill
        };
        let defs = vec![def("x"), def("x"), def("y"), def("x")];
        let by_var = HashMap::from([
            ("x".to_string(), HashSet::from([0, 1, 3])),
            ("y".to_string(), HashSet::from([2])),
        ]);
        let gen_by_block = vec![HashSet::from([1]), HashSet::from([2]), HashSet::new()];

        let kill = compute_kill_sets(&defs, &by_var, &gen_by_block);

        assert_eq!(kill.len(), 3);
        assert_eq!(kill[0], HashSet::from([0, 3]));
        assert!(kill[1].is_empty()); // y has a single definition
        assert!(kill[2].is_empty()); // nothing generated, nothing killed
    }

    // ---------- collect_defs ----------

    #[test]
    fn collect_defs_without_assignments_has_only_the_input() {
        let cfg = CfGraph::from_ast_minimal(&Cmd::Skip);
        let info = collect_defs(&cfg, "in");

        assert_eq!(
            info.defs,
            vec![VarAssignment { name: "in".to_string(), origin: DefSite::Input }]
        );
        assert_eq!(info.input_def, 0);
        assert_eq!(info.gen_by_block.len(), cfg.num_blocks());
        assert_eq!(info.kill_by_block.len(), cfg.num_blocks());
        assert!(info.gen_by_block.iter().all(|s| s.is_empty()));
        assert!(info.kill_by_block.iter().all(|s| s.is_empty()));
    }

    #[test]
    fn collect_defs_records_coordinates_of_each_assignment() {
        let cmd = seq(assign("x", num(1)), seq(assign("y", num(2)), assign("x", num(3))));
        let cfg = CfGraph::from_ast_minimal(&cmd).to_maximal_blocks();
        let body = assign_block(&cfg, "x", 1);

        let info = collect_defs(&cfg, "in");

        assert_eq!(info.defs.len(), 4);
        for (stmts_id, name) in ["x", "y", "x"].iter().enumerate() {
            let expected = VarAssignment {
                name: name.to_string(),
                origin: DefSite::StmtCoordinates { block_id: body, stmts_id },
            };
            assert_eq!(info.defs[stmts_id + 1], expected);
        }
        // only the last definition of x survives the block
        assert_eq!(info.gen_by_block[body.0], HashSet::from([2, 3]));
        assert_eq!(info.kill_by_block[body.0], HashSet::from([1]));
    }

    #[test]
    fn collect_defs_assigning_the_input_kills_the_input_definition() {
        let cfg = CfGraph::from_ast_minimal(&assign("in", num(5)));
        let body = assign_block(&cfg, "in", 5);

        let info = collect_defs(&cfg, "in");

        assert!(info.kill_by_block[body.0].contains(&info.input_def));
        assert!(!info.gen_by_block[body.0].contains(&info.input_def));
    }

    // ---------- straight-line programs ----------

    #[test]
    fn skip_propagates_the_input_definition() {
        let (cfg, rd) = analyze(Cmd::Skip, false);

        assert_eq!(rd.blocks.len(), cfg.num_blocks());
        assert_eq!(in_of(&cfg, &rd, cfg.entry()), set(&["in=input"]));
        assert_eq!(out_of(&cfg, &rd, cfg.entry()), set(&["in=input"]));
        assert_eq!(in_of(&cfg, &rd, cfg.exit()), set(&["in=input"]));
        assert_eq!(out_of(&cfg, &rd, cfg.exit()), set(&["in=input"]));
    }

    #[test]
    fn assignment_adds_a_definition() {
        let (cfg, rd) = analyze(assign("x", num(1)), false);

        assert_eq!(in_of(&cfg, &rd, cfg.exit()), set(&["in=input"]));
        assert_eq!(out_of(&cfg, &rd, cfg.exit()), set(&["in=input", "x=1"]));
    }

    #[test]
    fn assigning_the_input_variable_replaces_the_input_definition() {
        let (cfg, rd) = analyze(assign("in", num(5)), false);

        assert_eq!(out_of(&cfg, &rd, cfg.exit()), set(&["in=5"]));
    }

    #[test]
    fn redefinition_kills_the_previous_one() {
        let (cfg, rd) = analyze(seq(assign("x", num(1)), assign("x", num(2))), false);
        let second = assign_block(&cfg, "x", 2);

        assert_eq!(in_of(&cfg, &rd, second), set(&["in=input", "x=1"]));
        assert_eq!(out_of(&cfg, &rd, second), set(&["in=input", "x=2"]));
    }

    #[test]
    fn maximal_block_keeps_only_the_last_definition_of_each_variable() {
        let cmd = seq(assign("x", num(1)), seq(assign("y", num(2)), assign("x", num(3))));
        let (cfg, rd) = analyze(cmd, true);

        assert_eq!(out_of(&cfg, &rd, cfg.exit()), set(&["in=input", "x=3", "y=2"]));
    }

    // ---------- conditionals ----------

    #[test]
    fn join_unites_definitions_of_both_branches() {
        let cmd = if_(guard(0), assign("x", num(1)), assign("x", num(2)));
        let (cfg, rd) = analyze(cmd, false);

        let then_b = assign_block(&cfg, "x", 1);
        let else_b = assign_block(&cfg, "x", 2);
        // a branch must not see the definitions of the other one
        assert_eq!(in_of(&cfg, &rd, then_b), set(&["in=input"]));
        assert_eq!(in_of(&cfg, &rd, else_b), set(&["in=input"]));
        assert_eq!(in_of(&cfg, &rd, cfg.exit()), set(&["in=input", "x=1", "x=2"]));
    }

    #[test]
    fn definition_survives_if_one_branch_does_not_redefine() {
        let cmd = seq(assign("x", num(1)), if_(guard(0), assign("x", num(2)), Cmd::Skip));
        let (cfg, rd) = analyze(cmd, false);

        assert_eq!(in_of(&cfg, &rd, cfg.exit()), set(&["in=input", "x=1", "x=2"]));
    }

    #[test]
    fn definition_is_dead_if_both_branches_redefine() {
        let cmd = seq(assign("x", num(0)), if_(guard(0), assign("x", num(1)), assign("x", num(2))));
        let (cfg, rd) = analyze(cmd, false);

        assert_eq!(in_of(&cfg, &rd, cfg.exit()), set(&["in=input", "x=1", "x=2"]));
    }

    #[test]
    fn input_definition_survives_if_redefined_in_one_branch_only() {
        let cmd = if_(guard(0), assign("in", num(1)), Cmd::Skip);
        let (cfg, rd) = analyze(cmd, false);

        assert_eq!(in_of(&cfg, &rd, cfg.exit()), set(&["in=input", "in=1"]));
    }

    #[test]
    fn maximal_join_block_has_correct_coordinates_after_the_skip() {
        let cmd = seq(
            if_(guard(0), assign("x", num(1)), assign("x", num(2))),
            assign("z", num(3)),
        );
        let (cfg, rd) = analyze(cmd, true);
        let after = assign_block(&cfg, "z", 3);

        assert_eq!(in_of(&cfg, &rd, after), set(&["in=input", "x=1", "x=2"]));
        assert_eq!(out_of(&cfg, &rd, after), set(&["in=input", "x=1", "x=2", "z=3"]));
        // the join Skip is stmt 0, so 'z := 3' must be stmt 1
        let z = rd.defs.iter().find(|d| d.name == "z").unwrap();
        assert_eq!(z.origin, DefSite::StmtCoordinates { block_id: after, stmts_id: 1 });
    }

    // ---------- loops ----------

    #[test]
    fn back_edge_brings_body_definitions_to_the_condition() {
        let cmd = seq(assign("x", num(0)), while_(guard(10), incr("x")));
        let (cfg, rd) = analyze(cmd, false);
        let cond = cond_block(&cfg, 10);
        let body = cfg.successors(cond)[0];

        let both = set(&["in=input", "x=0", "x=expr"]);
        assert_eq!(in_of(&cfg, &rd, cond), both);
        assert_eq!(out_of(&cfg, &rd, cond), both);
        assert_eq!(in_of(&cfg, &rd, body), both);
        assert_eq!(out_of(&cfg, &rd, body), set(&["in=input", "x=expr"]));
        assert_eq!(out_of(&cfg, &rd, cfg.exit()), both);
    }

    #[test]
    fn definition_made_only_inside_loop_reaches_condition_and_exit() {
        let (cfg, rd) = analyze(while_(guard(1), assign("y", num(1))), false);
        let cond = cond_block(&cfg, 1);

        assert_eq!(in_of(&cfg, &rd, cond), set(&["in=input", "y=1"]));
        assert_eq!(out_of(&cfg, &rd, cfg.exit()), set(&["in=input", "y=1"]));
    }

    #[test]
    fn overwritten_definition_does_not_travel_along_the_back_edge() {
        let cmd = seq(
            assign("x", num(0)),
            while_(guard(1), seq(assign("x", num(1)), assign("x", num(2)))),
        );
        for maximal in [false, true] {
            let (cfg, rd) = analyze(cmd.clone(), maximal);
            let cond = cond_block(&cfg, 1);

            assert_eq!(in_of(&cfg, &rd, cond), set(&["in=input", "x=0", "x=2"]));
            assert_eq!(out_of(&cfg, &rd, cfg.exit()), set(&["in=input", "x=0", "x=2"]));
        }
    }

    #[test]
    fn nested_loops_propagate_through_both_back_edges() {
        let cmd = seq(
            assign("x", num(0)),
            while_(
                guard(1),
                seq(assign("y", num(1)), while_(guard(2), assign("x", num(2)))),
            ),
        );
        let (cfg, rd) = analyze(cmd, false);
        let all = set(&["in=input", "x=0", "x=2", "y=1"]);

        assert_eq!(in_of(&cfg, &rd, cond_block(&cfg, 1)), all);
        assert_eq!(in_of(&cfg, &rd, cond_block(&cfg, 2)), all);
        assert_eq!(out_of(&cfg, &rd, cfg.exit()), all);
    }

    // ---------- general properties ----------

    /// Checks the data-flow equations on every block, recomputing OUT
    /// statement by statement instead of using the Gen/Kill sets.
    #[test]
    fn result_satisfies_the_dataflow_equations() {
        for (p, cmd) in sample_programs().into_iter().enumerate() {
            for maximal in [false, true] {
                let (cfg, rd) = analyze(cmd.clone(), maximal);

                for i in 0..cfg.num_blocks() {
                    let b = BlockId(i);
                    let ctx = format!("program {p}, maximal {maximal}, block {i}");

                    let expected_in: HashSet<DefId> = if b == cfg.entry() {
                        rd.defs
                            .iter()
                            .enumerate()
                            .filter(|(_, d)| d.origin == DefSite::Input)
                            .map(|(id, _)| id)
                            .collect()
                    } else {
                        cfg.predecessors(b)
                            .iter()
                            .flat_map(|q| rd.blocks[q.0].output.iter().copied())
                            .collect()
                    };
                    assert_eq!(rd.blocks[i].input, expected_in, "IN, {ctx}");

                    let mut expected_out = expected_in;
                    for (stmts_id, stmt) in cfg.block(b).stmts.iter().enumerate() {
                        if let BasicStmt::Assign(name, _) = stmt {
                            expected_out.retain(|&d| rd.defs[d].name != *name);
                            let site = DefSite::StmtCoordinates { block_id: b, stmts_id };
                            let id = rd
                                .defs
                                .iter()
                                .position(|d| d.origin == site)
                                .expect("assignment without a definition");
                            expected_out.insert(id);
                        }
                    }
                    assert_eq!(rd.blocks[i].output, expected_out, "OUT, {ctx}");
                }
            }
        }
    }

    #[test]
    fn minimal_and_maximal_cfg_agree_at_the_exit() {
        for (p, cmd) in sample_programs().into_iter().enumerate() {
            let (min_cfg, min_rd) = analyze(cmd.clone(), false);
            let (max_cfg, max_rd) = analyze(cmd, true);

            assert_eq!(min_rd.defs.len(), max_rd.defs.len(), "program {p}");
            assert_eq!(
                out_of(&min_cfg, &min_rd, min_cfg.exit()),
                out_of(&max_cfg, &max_rd, max_cfg.exit()),
                "program {p}"
            );
        }
    }

    #[test]
    fn identical_assignments_are_distinct_definitions() {
        let cmd = if_(guard(0), assign("x", num(1)), assign("x", num(1)));
        let (cfg, rd) = analyze(cmd, false);

        assert_eq!(rd.defs.len(), 3);
        // input + one definition of x from each branch
        assert_eq!(rd.blocks[cfg.exit().0].input.len(), 3);
    }
}

