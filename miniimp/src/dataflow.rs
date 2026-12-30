//! This module provides shared data structures and helper functions for
//! data-flow analyses.
//!
//! It defines 'BlockFacts' to store the incoming and outgoing facts of each
//! basic block, utilities to collect variables from expressions, and a
//! generic fixpoint algorithm used by the individual analyses.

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