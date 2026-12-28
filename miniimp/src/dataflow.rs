//! This module provides shared data structures and helper functions for
//! data-flow analyses.
//!
//! It defines `BlockFacts` to store the incoming and outgoing facts of each
//! basic block, utilities to collect variables from expressions, and a
//! generic fixpoint algorithm used by the individual analyses.

use crate::ast::{ArithExpr, BoolExpr};
use std::collections::HashSet;
use std::hash::Hash;
use crate::cf_graph::BlockId;

pub mod defined_variables;
pub mod live_variables;
pub mod reaching_definitions;

/// Data-flow facts associated with a single basic block, holding its incoming
/// ('input') and outgoing ('output') sets for a fixed-point analysis.
pub struct BlockFacts<T> {
    pub input: HashSet<T>,
    pub output: HashSet<T>
}

impl<T> BlockFacts<T> {

    pub fn new () -> Self {
        Self {
            input: HashSet::new(),
            output: HashSet::new(),
        }
    }
}

/// Returns the variables that appear in a boolean expression.
pub fn collect_bool_vars (bool_expr: &BoolExpr, out: &mut HashSet<String>) {
    match bool_expr {
        BoolExpr::True | BoolExpr::False => {}
        BoolExpr::Not(inner) => collect_bool_vars(inner, out),
        BoolExpr::And(lhs, rhs) => {
            collect_bool_vars(lhs, out);
            collect_bool_vars(rhs, out);
        }
        BoolExpr::Lt(e1, e2) => {
            collect_arith_vars(e1, out);
            collect_arith_vars(e2, out);
        }
    }
}

/// Returns the variables that appear in an arithmetic expression.
pub fn collect_arith_vars (arith_expr: &ArithExpr, out: &mut HashSet<String>) {
    match arith_expr {
        ArithExpr::Num(_) => {}
        ArithExpr::Var(x) => {
            out.insert(x.clone());
        }
        ArithExpr::Add(e1, e2) | ArithExpr::Sub(e1, e2) | ArithExpr::Mul(e1, e2) => {
            collect_arith_vars(e1, out);
            collect_arith_vars(e2, out)
        },
    }
}

/// Computes a fixpoint by repeatedly applying 'step' to every block,
/// following the given order, until no set changes.
///
/// The analysis starting block is excluded because it has no predecessors
/// (forward analysis) or successors (backward analysis). Therefore, its
/// 'input' and 'output' sets are determined solely by the initial analysis
/// conditions and do not depend on other blocks. They are precomputed and
/// stored in 'result' before the fixpoint iteration begins.
///
/// 'step' is a closure (i.e. environment capture) that receives a block and the current facts, and
/// returns the block's new 'input' and 'output' sets.
fn fixpoint<T: Eq + Hash>(
    result: &mut [BlockFacts<T>],
    analisys_starting_block: BlockId,
    order: impl Iterator<Item = usize> + Clone,
    step: impl Fn(BlockId, &[BlockFacts<T>]) -> (HashSet<T>, HashSet<T>),
) {
    let mut changed = true;

    while changed {
        changed = false;

        for i in order.clone() {
            if i == analisys_starting_block.0 {
                continue;
            }

            let (new_input, new_output) = step(BlockId(i), result);

            if new_input != result[i].input {
                result[i].input = new_input;
                changed = true;
            }
            if new_output != result[i].output {
                result[i].output = new_output;
                changed = true;
            }
        }
    }
}