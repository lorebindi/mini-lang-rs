//! This module implements constant propagation and constant folding
//! optimizations on a control-flow graph (CFG).
//!
//! It uses reaching definitions analysis to identify assignments whose
//! reaching definitions all have the same known constant value. These
//! values are propagated through arithmetic and boolean expressions,
//! which are then simplified using constant folding.
//!
//! The optimization consists of three main steps:
//!     - Compute reaching definitions for the CFG.
//!     - Iteratively propagate known constant values until a fixpoint is reached.
//!     - Rewrite the CFG by substituting constant values and folding expressions.


use std::collections::{HashMap, HashSet};
use crate::ast::{ArithExpr, BoolExpr, Prog};
use crate::ast::ArithExpr::{Add, Mul, Num, Sub, Var};
use crate::ast::BoolExpr::*;
use crate::cf_graph::{BasicStmt, BlockId, CfGraph};
use crate::dataflow::reaching_definitions::{reaching_def_analysis, ReachingDefs, DefId, VarAssignment};


/// Recursively simplifies an arithmetic expression by evaluating constant
/// operations and applying basic arithmetic identities.
///
/// Operations that would overflow 'i64' are left unevaluated.
pub fn const_fold_arith(expr: &ArithExpr) -> ArithExpr {
    match expr {
        Num(n) => Num(*n),
        Var(x) => Var(x.clone()),
        Add(a, b) => {
            match (const_fold_arith(a), const_fold_arith(b)) {
                (Num(x), Num(y)) => match x.checked_add(y) {
                    Some(n) => Num(n),
                    // Preserve the operation if it cannot be evaluated safely.
                    None => Add(Box::new(Num(x)), Box::new(Num(y))),
                },
                (Num(0), e) | (e, Num(0)) => e,
                (a, b) => Add(Box::new(a), Box::new(b)),
            }
        }
        Sub(a, b) => {
            match (const_fold_arith(a), const_fold_arith(b)) {
                (Num(x), Num(y)) => match x.checked_sub(y) {
                    Some(n) => Num(n),
                    // Preserve the operation if it cannot be evaluated safely.
                    None => Sub(Box::new(Num(x)), Box::new(Num(y))),
                },
                (e, Num(0)) => e,
                (a, b) => Sub(Box::new(a), Box::new(b)),
            }
        },
        Mul(a, b) => {
            match (const_fold_arith(a), const_fold_arith(b)) {
                (Num(x), Num(y)) => match x.checked_mul(y) {
                    Some(n) => Num(n),
                    None => Mul(Box::new(Num(x)), Box::new(Num(y))),
                },
                (Num(0), _) | (_, Num(0)) => Num(0),
                (Num(1), e) | (e, Num(1)) => e,
                (a, b) => Mul(Box::new(a), Box::new(b)),
            }
        }
    }
}

/// Evaluates the constant parts of a boolean expression, bottom-up.
pub fn fold_bool(expr: &BoolExpr) -> BoolExpr {
    match expr {
        True => True,
        False => False,
        Not(b) => match fold_bool(b) {
            True => False,
            False => True,
            Not(inner) => *inner,
            b => Not(Box::new(b)),
        },
        And(a, b) => match (fold_bool(a), fold_bool(b)) {
            (False, _) | (_, False) => False,
            (True, e) | (e, True) => e,
            (a, b) => And(Box::new(a), Box::new(b)),
        },
        Lt(a, b) => match (const_fold_arith(a), const_fold_arith(b)) {
            (ArithExpr::Num(x), ArithExpr::Num(y)) => {
                if x < y { True } else { False }
            }
            (a, b) => Lt(Box::new(a), Box::new(b)),
        },
    }
}

/// In a cloned 'expr' replaces every variable that has a known value in 'env'
/// with that constant and returns it.
fn substitute_arith(expr: &ArithExpr, env: &HashMap<String, i64>) -> ArithExpr {
    match expr {
        Num(n) => Num(*n),
        Var(x) => match env.get(x) {
            Some(&n) => Num(n),
            None => Var(x.clone()),
        },
        Add(a, b) => Add(
            Box::new(substitute_arith(a, env)),
            Box::new(substitute_arith(b, env)),
        ),
        Sub(a, b) => Sub(
            Box::new(substitute_arith(a, env)),
            Box::new(substitute_arith(b, env)),
        ),
        Mul(a, b) => Mul(
            Box::new(substitute_arith(a, env)),
            Box::new(substitute_arith(b, env)),
        ),
    }
}

/// Replaces variables with their known constant values in a boolean expression.
fn substitute_bool(expr: &BoolExpr, env: &HashMap<String, i64>) -> BoolExpr {
    use BoolExpr::{And, False, Lt, Not, True};

    match expr {
        True => True,
        False => False,
        Not(b) => Not(Box::new(substitute_bool(b, env))),
        And(a, b) => And(
            Box::new(substitute_bool(a, env)),
            Box::new(substitute_bool(b, env)),
        ),
        Lt(a, b) => Lt(
            Box::new(substitute_arith(a, env)),
            Box::new(substitute_arith(b, env)),
        ),
    }
}

/// Builds an environment containing only variables whose currently
/// reaching definitions all have the same known constant value.
fn build_constant_env(curr_block_input_reach: &HashSet<DefId>, defs: &[VarAssignment], values: &HashMap<DefId, i64>) -> HashMap<String, i64> {
    // For each variable: Some(n) while all definitions agree on n, None otherwise
    let mut seen: HashMap<&str, Option<i64>> = HashMap::new();

    for &id in curr_block_input_reach {
        let value = values.get(&id).copied(); // None if not constant
        seen.entry(defs[id].name.as_str())
            .and_modify(|old| {
                // If the definitions disagree on the value,
                // x is no longer considered constant.
                if *old != value {
                    *old = None;
                }
            })
            .or_insert(value);
    }

    // Keep only the variables that are still constant:
    // HashMap<String, Option<i64>> --> HashMap<String, i64>
    seen.into_iter()
        .filter_map(|(name, value)| value.map(|n| (name.to_string(), n)))
        .collect()
}

/// Computes the constant values of reaching definitions by propagating
/// known constants through the CFG until no new constant values are found.
fn compute_constants(cf_graph: &CfGraph, reach_analysis: &ReachingDefs) -> HashMap<DefId, i64> {
    // values of constant variables, an absent variable has None
    let mut values: HashMap<DefId, i64> = HashMap::new();

    loop {
        let known_before = values.len();
        let mut def_id : DefId = reach_analysis.input_def;

        for i in 0..cf_graph.num_blocks() {
            let block_id = BlockId(i);
            let mut curr_block_input_reach = reach_analysis.blocks[i].input.clone();
            for stmt in cf_graph.block(block_id).stmts.iter() {
                if let BasicStmt::Assign(x, expr) = stmt {
                        def_id += 1;
                        // compute all the variables whose reaching definitions agree on the same known value.
                        let constant_env = build_constant_env(&curr_block_input_reach, &reach_analysis.defs, &values);
                        // compute the fold on 'expr' in the 'constant_env'
                        let folded = const_fold_arith(&substitute_arith(expr, &constant_env));
                        if let ArithExpr::Num(n) = folded {
                            values.insert(def_id, n);
                        }
                    // From here on, this is the only definition of x
                    curr_block_input_reach.retain(|&d| reach_analysis.defs[d].name != *x);
                    curr_block_input_reach.insert(def_id);
                }
            }
        }

        // Nothing new was found: fixpoint reached
        if values.len() == known_before {
            break;
        }
    }
    values
}

/// Updates the CFG by replacing constant expressions with their known values
/// and folding arithmetic and boolean expressions.
fn cfg_update(cfg: &mut CfGraph, reach_analysis: &ReachingDefs, constants: &HashMap<DefId, i64>) {
    let mut def_id = reach_analysis.input_def;
    for i in 0..cfg.num_blocks() {
        let block_id = BlockId(i);
        let mut curr_block_input_reach = reach_analysis.blocks[i].input.clone();
        for stmt in cfg.stmts_mut(block_id) {
            let env = build_constant_env(&curr_block_input_reach, &reach_analysis.defs, &constants);
            match stmt {
                BasicStmt::Assign(x, arith_expr) => {
                    def_id += 1;
                    *arith_expr = match constants.get(&def_id) {
                        Some(&n) => ArithExpr::Num(n),
                        None => const_fold_arith(&substitute_arith(arith_expr, &env)),
                    };

                    curr_block_input_reach.retain(|&d| reach_analysis.defs[d].name != *x);
                    curr_block_input_reach.insert(def_id);
                }
                BasicStmt::Condition(bool_expr) => {
                    *bool_expr = fold_bool(&substitute_bool(bool_expr, &env));
                }
                BasicStmt::Skip => {}
            }
        }
    }
}

pub fn constants_opt(prog: &Prog, cf_graph: &mut CfGraph) {
    // Compute the reaching definitions analysis
    let reach_analysis : ReachingDefs = reaching_def_analysis(prog, cf_graph);
    // Compute the constant value of reaching definitions
    let constants = compute_constants(&cf_graph, &reach_analysis);
    // Overwrite the cfg
    cfg_update(cf_graph, &reach_analysis, &constants);
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Cmd;
    use crate::test_utils::*;

    // ---------- helpers ----------

    /// Runs 'constants_opt' on both the minimal and the maximal CFG of 'body'.
    fn optimize(body: &Cmd) -> [CfGraph; 2] {
        let minimal = CfGraph::from_ast_minimal(body);
        let maximal = minimal.to_maximal_blocks();
        let program = prog("out", body.clone());
        [minimal, maximal].map(|mut cfg| {
            constants_opt(&program, &mut cfg);
            cfg
        })
    }

    fn stmts(cfg: &CfGraph) -> impl Iterator<Item = &BasicStmt> {
        (0..cfg.num_blocks()).flat_map(|i| cfg.block(BlockId(i)).stmts.iter())
    }

    /// Checks, on both CFGs, the right-hand sides of the assignments to 'x' in program order.
    #[track_caller]
    fn assert_rhs(cfgs: &[CfGraph; 2], x: &str, expected: &[ArithExpr]) {
        for (cfg, kind) in cfgs.iter().zip(["minimal", "maximal"]) {
            let found: Vec<ArithExpr> = stmts(cfg)
                .filter_map(|s| match s {
                    BasicStmt::Assign(v, e) if v == x => Some(e.clone()),
                    _ => None,
                })
                .collect();
            assert_eq!(found, expected, "assignments to '{x}', {kind} CFG");
        }
    }

    /// Checks, on both CFGs, the guards in program order.
    #[track_caller]
    fn assert_guards(cfgs: &[CfGraph; 2], expected: &[BoolExpr]) {
        for (cfg, kind) in cfgs.iter().zip(["minimal", "maximal"]) {
            let found: Vec<BoolExpr> = stmts(cfg)
                .filter_map(|s| match s {
                    BasicStmt::Condition(c) => Some(c.clone()),
                    _ => None,
                })
                .collect();
            assert_eq!(found, expected, "guards, {kind} CFG");
        }
    }

    // ---------- const_fold_arith ----------

    #[test]
    fn fold_arith_evaluates_nested_constants() {
        // e = (2 + 3) * (10 - 6)
        let e = mul(add(num(2), num(3)), sub(num(10), num(6)));
        assert_eq!(const_fold_arith(&e), num(20));
    }

    #[test]
    fn fold_arith_applies_identities() {
        let x = || var("x");
        for e in [add(x(), num(0)), add(num(0), x()), sub(x(), num(0)), mul(x(), num(1)), mul(num(1), x())] {
            assert_eq!(const_fold_arith(&e), x());
        }
        assert_eq!(const_fold_arith(&mul(x(), num(0))), num(0));
        assert_eq!(const_fold_arith(&mul(num(0), x())), num(0));
        // '0 - x' is not 'x'
        assert_eq!(const_fold_arith(&sub(num(0), x())), sub(num(0), x()));
    }

    #[test]
    fn fold_arith_leaves_overflows_unevaluated() {
        for e in [add(num(i64::MAX), num(1)), sub(num(i64::MIN), num(1)), mul(num(i64::MAX), num(2))] {
            assert_eq!(const_fold_arith(&e), e);
        }
    }

    // ---------- fold_bool ----------

    #[test]
    fn fold_bool_compares_constants() {
        assert_eq!(fold_bool(&lt(num(1), num(2))), True);
        assert_eq!(fold_bool(&lt(num(2), num(2))), False);
        assert_eq!(fold_bool(&lt(add(num(1), num(1)), num(1))), False);
    }

    #[test]
    fn fold_bool_simplifies_not_and_and() {
        let p = || lt(var("x"), num(1));
        assert_eq!(fold_bool(&not(True)), False);
        assert_eq!(fold_bool(&not(not(p()))), p());
        assert_eq!(fold_bool(&and(True, p())), p());
        assert_eq!(fold_bool(&and(p(), True)), p());
        assert_eq!(fold_bool(&and(p(), False)), False);
    }

    // ---------- substitution ----------

    #[test]
    fn substitute_arith_replaces_only_known_variables() {
        // env = {a->5}
        let env = HashMap::from([("a".to_string(), 5)]);
        // e = (a + b) - (a * 2)
        let e = sub(add(var("a"), var("b")), mul(var("a"), num(2)));
        // expected = (5 + b) - (5 * 2)
        let expected = sub(add(num(5), var("b")), mul(num(5), num(2)));
        assert_eq!(substitute_arith(&e, &env), expected);
    }

    #[test]
    fn substitute_bool_reaches_every_subexpression() {
        // env = {a->5}
        let env = HashMap::from([("a".to_string(), 5)]);
        // e = (a < b) && (b < a)
        let e = and(not(lt(var("a"), var("b"))), lt(var("b"), var("a")));
        // expected = (5 < b) && (b < 5)
        let expected = and(not(lt(num(5), var("b"))), lt(var("b"), num(5)));
        assert_eq!(substitute_bool(&e, &env), expected);
    }

    // ---------- build_constant_env ----------

    /// Builds the environment for definitions of 'x' with the given values.
    fn env_of_x(values: &[Option<i64>]) -> HashMap<String, i64> {
        // Get real 'VarAssignment's from a program that assigns 'x' many times
        let body = values.iter().fold(Cmd::Skip, |acc, _| seq(acc, assign("x", num(0))));
        let reach = reaching_def_analysis(&prog("out", body.clone()), &CfGraph::from_ast_minimal(&body));

        let ids: HashSet<DefId> = (1..=values.len()).collect();
        let known = values.iter().enumerate().filter_map(|(i, v)| v.map(|n| (i + 1, n))).collect();
        build_constant_env(&ids, &reach.defs, &known)
    }

    #[test]
    fn env_keeps_a_variable_only_if_all_definitions_agree() {
        assert_eq!(env_of_x(&[Some(3), Some(3)]).get("x"), Some(&3));
        assert!(env_of_x(&[Some(3), Some(4)]).is_empty());
        assert!(env_of_x(&[Some(3), None]).is_empty());
        assert!(env_of_x(&[None, Some(3)]).is_empty());
        // A later agreeing definition must not restore a discarded variable
        assert!(env_of_x(&[Some(3), Some(4), Some(3)]).is_empty());
        assert!(env_of_x(&[]).is_empty());
    }

    // ---------- compute_constants ----------

    #[test]
    fn compute_constants_maps_definitions_to_values() {
        // ids: 0 = input, 1 = a, 2 = b, 3 = c
        // a = 2; b = a + 3; c = in;
        let body = seq(
            assign("a", num(2)),
            seq(assign("b", add(var("a"), num(3))), assign("c", var("in"))),
        );
        let cfg = CfGraph::from_ast_minimal(&body);
        let reach = reaching_def_analysis(&prog("out", body), &cfg);
        assert_eq!(compute_constants(&cfg, &reach), HashMap::from([(1, 2), (2, 5)]));
    }

    // ---------- constants_opt: straight-line code ----------

    #[test]
    fn constants_propagate_through_a_chain() {
        // a = 2; b = a * a; out = b - 1;
        let cfgs = optimize(&seq(
            assign("a", num(2)),
            seq(assign("b", mul(var("a"), var("a"))), assign("out", sub(var("b"), num(1)))),
        ));
        assert_rhs(&cfgs, "b", &[num(4)]);
        assert_rhs(&cfgs, "out", &[num(3)]);
    }

    #[test]
    fn partially_constant_expression_is_simplified() {
        // a = 5; out = a + in;
        let cfgs = optimize(&seq(assign("a", num(5)), assign("out", add(var("a"), var("in")))));
        assert_rhs(&cfgs, "out", &[add(num(5), var("in"))]);
    }

    #[test]
    fn input_is_never_a_constant() {
        // out = in + 1;
        let cfgs = optimize(&assign("out", add(var("in"), num(1))));
        assert_rhs(&cfgs, "out", &[add(var("in"), num(1))]);
    }

    #[test]
    fn redefinition_uses_the_latest_value() {
        // a = 1; a = a + 1; out = a;
        let cfgs = optimize(&seq(
            assign("a", num(1)),
            seq(assign("a", add(var("a"), num(1))), assign("out", var("a"))),
        ));
        assert_rhs(&cfgs, "a", &[num(1), num(2)]);
        assert_rhs(&cfgs, "out", &[num(2)]);
    }

    // ---------- constants_opt: if ----------

    #[test]
    fn same_value_in_both_branches_is_propagated() {
        // if in < 0 { x = 7; } else { x = 7; } out = x;
        let cfgs = optimize(&seq(
            if_(lt(var("in"), num(0)), assign("x", num(7)), assign("x", num(7))),
            assign("out", var("x")),
        ));
        assert_rhs(&cfgs, "out", &[num(7)]);
    }

    #[test]
    fn different_values_in_the_branches_are_not_propagated() {
        // if in < 0 { x = 1; } else { x = 2; } out = x;
        let cfgs = optimize(&seq(
            if_(lt(var("in"), num(0)), assign("x", num(1)), assign("x", num(2))),
            assign("out", var("x")),
        ));
        assert_rhs(&cfgs, "out", &[var("x")]);
    }

    #[test]
    fn constant_guard_is_folded() {
        // a = 3; if a < 10 { out = 1; } else { out = 2; }
        let cfgs = optimize(&seq(
            assign("a", num(3)),
            if_(lt(var("a"), num(10)), assign("out", num(1)), assign("out", num(2))),
        ));
        assert_guards(&cfgs, &[True]);
    }

    // With maximal blocks the join and the following statements share a block:
    // the old value of 'a' must not survive the assignment 'a := in'
    #[test]
    fn redefinition_inside_a_block_kills_the_incoming_constant() {
        // a = 1; if in < 0 { skip; } else { skip; } a = in; out = a;
        let cfgs = optimize(&seq(
            assign("a", num(1)),
            seq(
                if_(lt(var("in"), num(0)), Cmd::Skip, Cmd::Skip),
                seq(assign("a", var("in")), assign("out", var("a"))),
            ),
        ));
        assert_rhs(&cfgs, "out", &[var("a")]);
    }

    // ---------- constants_opt: while ----------

    #[test]
    fn variable_changed_by_a_loop_is_not_constant() {
        // x = 1; while x < in { x = x + 1; } out = x;
        let cfgs = optimize(&seq(
            assign("x", num(1)),
            seq(
                while_(lt(var("x"), var("in")), assign("x", add(var("x"), num(1)))),
                assign("out", var("x")),
            ),
        ));
        assert_guards(&cfgs, &[lt(var("x"), var("in"))]);
        assert_rhs(&cfgs, "x", &[num(1), add(var("x"), num(1))]);
        assert_rhs(&cfgs, "out", &[var("x")]);
    }

    #[test]
    fn constant_untouched_by_a_loop_is_propagated_into_it() {
        // k = 2; out = 0; while out < in { out = out + k; }
        let cfgs = optimize(&seq(
            assign("k", num(2)),
            seq(
                assign("out", num(0)),
                while_(lt(var("out"), var("in")), assign("out", add(var("out"), var("k")))),
            ),
        ));
        assert_guards(&cfgs, &[lt(var("out"), var("in"))]);
        assert_rhs(&cfgs, "out", &[num(0), add(var("out"), num(2))]);
    }

    // Known limit of this approach: the definition in the loop depends on itself,
    // so it never becomes known. The result is less precise, but still correct.
    #[test]
    fn self_dependent_definition_in_a_loop_stays_unknown() {
        // x = 1; while 0 < in { x = x * 1; } out = x;
        let cfgs = optimize(&seq(
            assign("x", num(1)),
            seq(
                while_(lt(num(0), var("in")), assign("x", mul(var("x"), num(1)))),
                assign("out", var("x")),
            ),
        ));
        assert_rhs(&cfgs, "out", &[var("x")]);
    }

    // ---------- constants_opt: semantics ----------

    /// Executes the CFG and returns the value of "out".
    fn run(cfg: &CfGraph, input: i64) -> i64 {
        fn arith(e: &ArithExpr, m: &HashMap<String, i64>) -> i64 {
            match e {
                Num(n) => *n,
                Var(x) => m[x],
                Add(a, b) => arith(a, m) + arith(b, m),
                Sub(a, b) => arith(a, m) - arith(b, m),
                Mul(a, b) => arith(a, m) * arith(b, m),
            }
        }
        fn boolean(e: &BoolExpr, m: &HashMap<String, i64>) -> bool {
            match e {
                True => true,
                False => false,
                Not(b) => !boolean(b, m),
                And(a, b) => boolean(a, m) && boolean(b, m),
                Lt(a, b) => arith(a, m) < arith(b, m),
            }
        }

        let mut memory = HashMap::from([("in".to_string(), input)]);
        let mut block = cfg.entry();
        for _ in 0..1_000 {
            let mut branch = 0; // successors are [true, false]
            for stmt in &cfg.block(block).stmts {
                match stmt {
                    BasicStmt::Skip => {}
                    BasicStmt::Assign(x, e) => {
                        let value = arith(e, &memory);
                        memory.insert(x.clone(), value);
                    }
                    BasicStmt::Condition(c) => branch = usize::from(!boolean(c, &memory)),
                }
            }
            if block == cfg.exit() {
                return memory["out"];
            }
            block = cfg.successors(block)[branch];
        }
        panic!("the program did not terminate");
    }

    #[test]
    fn optimization_preserves_the_result() {
        // k := 3; i := 0; out := 0;
        // while i < in do (if i < k then out := out + k else out := out + 1; i := i + 1)
        let body = seq(
            seq(assign("k", num(3)), seq(assign("i", num(0)), assign("out", num(0)))),
            while_(
                lt(var("i"), var("in")),
                seq(
                    if_(
                        lt(var("i"), var("k")),
                        assign("out", add(var("out"), var("k"))),
                        assign("out", add(var("out"), num(1))),
                    ),
                    assign("i", add(var("i"), num(1))),
                ),
            ),
        );
        let original = CfGraph::from_ast_minimal(&body);
        for optimized in optimize(&body) {
            for input in -2..10 {
                assert_eq!(run(&optimized, input), run(&original, input), "in = {input}");
            }
        }
    }
}