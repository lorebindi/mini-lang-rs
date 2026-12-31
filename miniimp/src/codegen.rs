//! Public interface for MiniImp code generation.
//!
//! Provides the entry point for generating LLVM IR, applying optimization
//! passes, and writing the resulting module to a file.

pub mod llvm;

use std::error::Error;
use std::path::Path;
use std::process::Command;
use inkwell::context::Context;

use crate::ast::Prog;
use crate::cf_graph::CfGraph;
use crate::codegen::llvm::LLVMCodeGen;

/// Generates LLVM IR for the given MiniImp program and CFG.
///
/// Translates the CFG, promotes local variables to SSA form using 'mem2reg',
/// optionally applies additional optimization passes, and writes the
/// resulting LLVM IR to the specified file.
pub fn generate_llvm(prog: &Prog, cfg: &CfGraph, extra_passes: Option<&str>, path: &Path,) -> Result<(), Box<dyn Error>> {
    let context = Context::create();
    let mut codegen = LLVMCodeGen::new(&context);

    // Generate LLVM IR from the CFG.
    codegen.generate(prog, cfg)?;

    // Write the unoptimized IR (e.g. output.unopt.ll).
    let unoptimized = path.with_extension("unopt.ll");
    codegen.write_to_file(&unoptimized)?;

    // mem2reg is mandatory, other passes are optional.
    let passes = match extra_passes {
        Some(extra) => format!("mem2reg,{extra}"),
        None => "mem2reg".to_string(),
    };

    let status = Command::new("opt")
        .arg("-S") // textual IR output
        .arg(format!("-passes={passes}"))
        .arg(&unoptimized)
        .arg("-o")
        .arg(path)
        .status()?;

    if !status.success() {
        return Err(format!("opt failed: {status}").into());
    }
    Ok(())

    /*// Mandatory pass: promote variables to SSA registers.
    codegen.optimize("mem2reg")?;

    // Optional additional optimizations.
    if let Some(passes) = extra_passes {
        codegen.optimize(passes)?;
    }

    codegen.write_to_file(path)?;

    Ok(())*/
}