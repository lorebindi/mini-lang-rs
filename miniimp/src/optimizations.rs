//! Optimization pipeline for MiniImp programs.
//!
//! Performs preliminary static analysis to detect potentially undefined
//! variables, followed by constant propagation and folding, and dead store
//! elimination. The resulting CFG uses the block granularity selected
//! by the caller, with maximal blocks as the default.

mod dead_store_elimination;
mod constant_optimization;
mod undefined_variables;

use crate::ast::Prog;
use crate::cf_graph::CfGraph;
use crate::optimizations::constant_optimization::constants_opt;
use crate::optimizations::dead_store_elimination::optimize_dead_stores;
use crate::optimizations::undefined_variables::{get_undefined_variables, UndefinedVariables};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockMode {
    Minimal,
    Maximal,
}

/// Applies the optimization pipeline to a CFG.
///
/// Converts minimal CFGs into maximal CFGs before optimization. Then checks
/// for potentially undefined variables and returns an error if any are found.
/// If the check succeeds, applies constant propagation and folding, followed
/// by dead store elimination.
///
/// The input CFG is left unchanged. The returned CFG always uses maximal blocks.
pub fn optimization_pipeline_with_mode(prog: &Prog, cfg: &CfGraph, mode: BlockMode) -> Result<CfGraph, UndefinedVariables> {
    let mut cfg = match mode {
        BlockMode::Minimal => cfg.clone(),
        BlockMode::Maximal if cfg.is_minimal() => cfg.to_maximal_blocks(),
        BlockMode::Maximal => cfg.clone(),
    };

    // First, undefined variable analysis
    let undefined = get_undefined_variables(prog, &cfg);
    if !undefined.is_empty() {
        let mut names: Vec<String> = undefined.into_iter().collect();
        names.sort();
        return Err(UndefinedVariables(names));
    }
    // Second, constants optimization (fold + propagation)
    constants_opt(prog, &mut cfg);
    // Third, dead store optimization
    optimize_dead_stores(prog, &mut cfg);

    Ok(cfg)
}

/// Applies the optimization pipeline using maximal basic blocks by default.
pub fn optimization_pipeline(prog: &Prog, cfg: &CfGraph) -> Result<CfGraph, UndefinedVariables> {
    optimization_pipeline_with_mode(prog, cfg, BlockMode::Maximal)
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use crate::ast::{ArithExpr, BoolExpr, Cmd};
    use crate::cf_graph::{BasicStmt, BlockId};
    use crate::test_utils::*;

    // ---------- helpers ----------

    fn run_pipeline_with_mode(body: &Cmd, mode: BlockMode) -> Result<CfGraph, UndefinedVariables> {
        optimization_pipeline_with_mode(
            &prog("out", body.clone()),
            &CfGraph::from_ast_minimal(body),
            mode,
        )
    }

    fn optimized_with_mode(body: &Cmd, mode: BlockMode) -> CfGraph {
        run_pipeline_with_mode(body, mode)
            .expect("the program has no undefined variables")
    }

    fn run_pipeline(body: &Cmd) -> Result<CfGraph, UndefinedVariables> {
        run_pipeline_with_mode(body, BlockMode::Maximal)
    }

    fn optimized(body: &Cmd) -> CfGraph {
        optimized_with_mode(body, BlockMode::Maximal)
    }

    fn stmts(cfg: &CfGraph) -> impl Iterator<Item = &BasicStmt> {
        (0..cfg.num_blocks()).flat_map(|i| cfg.block(BlockId(i)).stmts.iter())
    }

    /// Collects all assignments in the CFG, preserving block order and ignoring
    /// non-assignment statements.
    fn assignments(cfg: &CfGraph) -> Vec<(String, ArithExpr)> {
        stmts(cfg)
            .filter_map(|s| match s {
                BasicStmt::Assign(x, e) => Some((x.clone(), e.clone())),
                _ => None,
            })
            .collect()
    }

    /// Collects all conditions in the CFG, preserving block order and ignoring
    /// non-condition statements.
    fn guards(cfg: &CfGraph) -> Vec<BoolExpr> {
        stmts(cfg)
            .filter_map(|s| match s {
                BasicStmt::Condition(c) => Some(c.clone()),
                _ => None,
            })
            .collect()
    }

    /// Creates an assignment pair from a variable name and an arithmetic expression.
    fn a(x: &str, e: ArithExpr) -> (String, ArithExpr) {
        (x.to_string(), e)
    }

    /// Combines a sequence of commands into a single block, returning `Skip`
    /// if the iterator is empty.
    fn block(cmds: impl IntoIterator<Item = Cmd>) -> Cmd {
        cmds.into_iter().reduce(seq).unwrap_or(Cmd::Skip)
    }

    /// Creates an undefined-variable error from a slice of variable names.
    fn undefined(names: &[&str]) -> Option<UndefinedVariables> {
        Some(UndefinedVariables(names.iter().map(|n| n.to_string()).collect()))
    }

    // ---------- errors ----------

    #[test]
    fn undefined_variables_are_reported_in_alphabetical_order() {
        // body -> out := z + (b + m)
        let body = assign("out", add(var("z"), add(var("b"), var("m"))));
        assert_eq!(run_pipeline(&body).err(), undefined(&["b", "m", "z"]));
    }

    #[test]
    fn missing_output_is_an_error() {
        assert_eq!(run_pipeline(&Cmd::Skip).err(), undefined(&["out"]));
    }

    // Folding 'x * 0' first would hide the error
    #[test]
    fn error_is_found_before_folding_removes_the_use() {
        // body -> out := x * 0
        let body = assign("out", mul(var("x"), num(0)));
        assert_eq!(run_pipeline(&body).err(), undefined(&["x"]));
    }

    // Removing the dead store first would hide the error
    #[test]
    fn error_is_found_before_dead_store_elimination() {
        // body -> dead := x; out := 1
        let body = block([assign("dead", var("x")), assign("out", num(1))]);
        assert_eq!(run_pipeline(&body).err(), undefined(&["x"]));
    }

    // ---------- constants + dead stores ----------

    #[test]
    fn propagation_creates_dead_stores_that_are_removed() {
        // body -> a := 5; out := a + in
        let body = block([
            assign("a", num(5)),
            assign("out", add(var("a"), var("in"))),
        ]);
        assert_eq!(
            assignments(&optimized(&body)),
            [a("out", add(num(5), var("in")))]
        );
    }

    #[test]
    fn constant_chain_collapses_into_the_output() {
        // body -> a := 2; b := a * a; out := b - 1
        let body = block([
            assign("a", num(2)),
            assign("b", mul(var("a"), var("a"))),
            assign("out", sub(var("b"), num(1))),
        ]);
        assert_eq!(assignments(&optimized(&body)), [a("out", num(3))]);
    }

    #[test]
    fn chain_of_unused_variables_is_removed() {
        // body -> a := in; b := a; c := b; out := in
        let body = block([
            assign("a", var("in")),
            assign("b", var("a")),
            assign("c", var("b")),
            assign("out", var("in")),
        ]);
        assert_eq!(assignments(&optimized(&body)), [a("out", var("in"))]);
    }

    #[test]
    fn old_constant_does_not_survive_a_redefinition() {
        // body -> x := 1; if in < 0 then skip else skip; x := in; out := x
        let body = block([
            assign("x", num(1)),
            if_(lt(var("in"), num(0)), Cmd::Skip, Cmd::Skip),
            assign("x", var("in")),
            assign("out", var("x")),
        ]);
        assert_eq!(
            assignments(&optimized(&body)),
            [a("x", var("in")), a("out", var("x"))]
        );
    }

    // ---------- control flow ----------

    #[test]
    fn constant_guard_is_folded_and_its_variable_removed() {
        // body -> k := 3; if k < 10 then out := 1 else out := 2
        let body = block([
            assign("k", num(3)),
            if_(lt(var("k"), num(10)), assign("out", num(1)), assign("out", num(2))),
        ]);
        let cfg = optimized(&body);
        assert_eq!(guards(&cfg), [BoolExpr::True]);
        // Dead branches are not removed by this pipeline
        assert_eq!(assignments(&cfg), [a("out", num(1)), a("out", num(2))]);
    }

    #[test]
    fn variables_needed_by_a_loop_are_kept() {
        // body ->
        // step := 2;
        // out := 0;
        // while out < in do
        //      out := out + step
        let body = block([
            assign("step", num(2)),
            assign("out", num(0)),
            while_(
                lt(var("out"), var("in")),
                assign("out", add(var("out"), var("step"))),
            ),
        ]);
        let cfg = optimized(&body);
        assert_eq!(guards(&cfg), [lt(var("out"), var("in"))]);
        assert_eq!(
            assignments(&cfg),
            [
                a("out", num(0)),
                a("out", add(var("out"), num(2)))
            ]
        );
    }

    // ---------- properties ----------

    /// Sample programs with no undefined variables, all terminating.
    fn samples() -> Vec<Cmd> {
        // loop_with_if: k := 3; i := 0; out := 0;
        // while i < in do
        //     if i < k then out := out + k else out := out + 1;
        //     i := i + 1
        let loop_with_if = block([
            assign("k", num(3)),
            assign("i", num(0)),
            assign("out", num(0)),
            while_(
                lt(var("i"), var("in")),
                block([
                    if_(
                        lt(var("i"), var("k")),
                        assign("out", add(var("out"), var("k"))),
                        assign("out", add(var("out"), num(1))),
                    ),
                    assign("i", add(var("i"), num(1))),
                ]),
            ),
        ]);

        // branches: a := 4;
        // if in < a then b := a + 1 else b := 5;
        // unused := b * in;
        // out := b + in
        let branches = block([
            assign("a", num(4)),
            if_(
                lt(var("in"), var("a")),
                assign("b", add(var("a"), num(1))),
                assign("b", num(5)),
            ),
            assign("unused", mul(var("b"), var("in"))),
            assign("out", add(var("b"), var("in"))),
        ]);

        // nested_loops: i := 0; out := 0;
        // while i < in do
        //     j := 0;
        //     while j < i do
        //         out := out + j;
        //         j := j + 1;
        //     i := i + 1
        let nested_loops = block([
            assign("i", num(0)),
            assign("out", num(0)),
            while_(
                lt(var("i"), var("in")),
                block([
                    assign("j", num(0)),
                    while_(
                        lt(var("j"), var("i")),
                        block([
                            assign("out", add(var("out"), var("j"))),
                            assign("j", add(var("j"), num(1))),
                        ]),
                    ),
                    assign("i", add(var("i"), num(1))),
                ]),
            ),
        ]);

        vec![loop_with_if, branches, nested_loops]
    }

    /// Executes the CFG and returns the value of "out".
    fn execute(cfg: &CfGraph, input: i64) -> i64 {
        fn arith(e: &ArithExpr, m: &HashMap<String, i64>) -> i64 {
            match e {
                ArithExpr::Num(n) => *n,
                ArithExpr::Var(x) => m[x],
                ArithExpr::Add(a, b) => arith(a, m) + arith(b, m),
                ArithExpr::Sub(a, b) => arith(a, m) - arith(b, m),
                ArithExpr::Mul(a, b) => arith(a, m) * arith(b, m),
            }
        }

        fn boolean(e: &BoolExpr, m: &HashMap<String, i64>) -> bool {
            match e {
                BoolExpr::True => true,
                BoolExpr::False => false,
                BoolExpr::Not(b) => !boolean(b, m),
                BoolExpr::And(a, b) => boolean(a, m) && boolean(b, m),
                BoolExpr::Lt(a, b) => arith(a, m) < arith(b, m),
            }
        }

        let mut memory = HashMap::from([("in".to_string(), input)]);
        let mut current = cfg.entry();

        for _ in 0..10_000 {
            let mut branch = 0; // successors are [true, false]

            for stmt in &cfg.block(current).stmts {
                match stmt {
                    BasicStmt::Skip => {}
                    BasicStmt::Assign(x, e) => {
                        let value = arith(e, &memory);
                        memory.insert(x.clone(), value);
                    }
                    BasicStmt::Condition(c) => {
                        branch = usize::from(!boolean(c, &memory));
                    }
                }
            }

            if current == cfg.exit() {
                return memory["out"];
            }

            current = cfg.successors(current)[branch];
        }

        panic!("the program did not terminate");
    }

    #[test]
    fn result_uses_the_requested_block_granularity() {
        for body in samples() {
            let original = CfGraph::from_ast_minimal(&body);
            let before = assignments(&original);
            let program = prog("out", body);

            let minimal = optimization_pipeline_with_mode(
                &program,
                &original,
                BlockMode::Minimal,
            )
                .unwrap();

            let maximal = optimization_pipeline_with_mode(
                &program,
                &original,
                BlockMode::Maximal,
            )
                .unwrap();

            assert!(minimal.is_minimal());
            assert!(maximal.is_maximal());

            // The input CFG must remain unchanged.
            assert!(original.is_minimal());
            assert_eq!(assignments(&original), before);
        }
    }

    #[test]
    fn minimal_and_maximal_modes_produce_equivalent_results() {
        for body in samples() {
            let minimal = optimized_with_mode(&body, BlockMode::Minimal);
            let maximal = optimized_with_mode(&body, BlockMode::Maximal);

            assert_eq!(assignments(&minimal), assignments(&maximal));
            assert_eq!(guards(&minimal), guards(&maximal));
        }
    }

    #[test]
    fn optimized_programs_compute_the_same_result_in_both_modes() {
        for (n, body) in samples().iter().enumerate() {
            let original = CfGraph::from_ast_minimal(body);

            for mode in [BlockMode::Minimal, BlockMode::Maximal] {
                let result = optimized_with_mode(body, mode);

                for input in -3..12 {
                    assert_eq!(
                        execute(&result, input),
                        execute(&original, input),
                        "sample {n}, mode: {mode:?}, in = {input}"
                    );
                }
            }
        }
    }

    #[test]
    fn running_the_pipeline_twice_changes_nothing() {
        for body in samples() {
            let program = prog("out", body.clone());

            for mode in [BlockMode::Minimal, BlockMode::Maximal] {
                let once = optimized_with_mode(&body, mode);
                let twice = optimization_pipeline_with_mode(
                    &program,
                    &once,
                    mode,
                )
                    .unwrap();

                assert_eq!(assignments(&once), assignments(&twice));
                assert_eq!(guards(&once), guards(&twice));

                match mode {
                    BlockMode::Minimal => assert!(twice.is_minimal()),
                    BlockMode::Maximal => assert!(twice.is_maximal()),
                }
            }
        }
    }
}