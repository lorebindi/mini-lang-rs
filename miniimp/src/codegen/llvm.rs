//! LLVM backend for MiniImp.
//!
//! Translates MiniImp control-flow graphs (CFGs) into LLVM IR using Inkwell.
//! Each CFG block corresponds to one LLVM basic block, named 'bb{i}' using
//! its CFG block ID. Minimal and maximal CFGs are both supported, producing
//! different IR structures while preserving program semantics.
//!
//! Naming:
//!
//! LLVM automatically assigns unique names to instructions, adding numeric
//! suffixes when necessary. The code generator identifies variables and blocks
//! through the 'variables' and 'blocks' maps, rather than their LLVM names.
//!
//! Stack-to-SSA conversion:
//!
//! Variables are allocated with 'alloca i64' in the entry block, while reads
//! and assignments use 'load' and 'store'. The input parameter initializes
//! the input variable. LLVM's 'mem2reg' pass promotes eligible allocations
//! to SSA values and inserts the required phi nodes, avoiding manual SSA
//! construction or dominance frontier computation.

use std::collections::{HashMap};
use std::error::Error;
use std::path::Path;
use inkwell::basic_block::BasicBlock as LlvmBlock; // alias: avoid the conflict with cfg BasicBlock
use inkwell::builder::{Builder, BuilderError};
use inkwell::context::Context;
use inkwell::IntPredicate;
use inkwell::module::Module;
use inkwell::values::{FunctionValue, IntValue, PointerValue};
use inkwell::OptimizationLevel;
use inkwell::passes::PassBuilderOptions;
use inkwell::targets::{CodeModel, InitializationConfig, RelocMode, Target, TargetMachine};

use crate::ast::{ArithExpr, BoolExpr, Prog};
use crate::cf_graph::{BasicStmt, BlockId, CfGraph};

/// Generates LLVM IR from a MiniImp control-flow graph (CFG).
///
/// Maintains the LLVM context, module, and builder, together with mappings
/// between MiniImp variables and LLVM memory locations, and between CFG
/// block identifiers and their corresponding LLVM basic blocks.
pub struct LLVMCodeGen<'ctx> {
    context: &'ctx Context, // Provides the LLVM types and object creation facilities.
    module: Module<'ctx>,   // Contains the generated LLVM functions and global declarations.
    builder: Builder<'ctx>, // Builds LLVM instructions inside basic blocks.

    variables: HashMap<String, PointerValue<'ctx>>, // Maps each variable to its corresponding LLVM memory address.
    blocks: HashMap<BlockId, LlvmBlock<'ctx>>, // Maps each CFG block ID to its corresponding LLVM basic block.
}

impl<'ctx> LLVMCodeGen<'ctx> {
    pub fn new(context: &'ctx Context) -> Self {
        Self {
            context,
            module: context.create_module("func"),
            builder: context.create_builder(),
            variables: HashMap::new(),
            blocks: HashMap::new(),
        }
    }

    /// Declare 'i64 func(i64)' in the module.
    fn declare_function(&self) -> FunctionValue<'ctx> {
        let i64_type = self.context.i64_type();
        let fn_type = i64_type.fn_type(&[i64_type.into()], false);

        self.module.add_function("func", fn_type, None)
    }

    /// Allocates LLVM memory locations for all variables used in the program.
    ///
    /// Collects variables from the CFG, includes the program's input and output
    /// variables, and stores their corresponding LLVM pointers in the variable map.
    fn fill_variables(&mut self, prog: &Prog, cfg: &CfGraph) -> Result<(), BuilderError> {
        let mut variables = cfg.collect_variables();
        variables.insert(prog.input.clone());
        variables.insert(prog.output.clone());
        let i64_type = self.context.i64_type();
        for var in variables {
            let ptr = self.builder.build_alloca(i64_type, &var)?;
            self.variables.insert(var, ptr);
        }
        Ok(())
    }

    /// Stores the function parameter into the input variable.
    fn store_input(&self, prog: &Prog, function: FunctionValue<'ctx>) -> Result<(), Box<dyn Error>> {
        let param = function
            .get_nth_param(0)
            .ok_or("missing function parameter")?
            .into_int_value();
        self.builder.build_store(self.variables[&prog.input], param)?;
        Ok(())
    }

    /// Creates the function's entry block, allocates memory for all program
    /// variables, and initializes the input variable with the function parameter.
    /// Leaves the builder positioned at the end of the entry block.
    fn build_entry_block(&mut self, function: FunctionValue<'ctx>, prog: &Prog, cfg: &CfGraph) -> Result<(), Box<dyn Error>> {
        // Create the entry block and position the builder at its end.
        let entry = self.context.append_basic_block(function, "entry");
        self.builder.position_at_end(entry);

        // Allocate memory for all program variables.
        self.fill_variables(prog, cfg)?;

        // Initialize the input variable with the function parameter.
        self.store_input(prog, function)?;

        Ok(())
    }

    /// Creates one empty LLVM block for every CFG block, then makes the entry
    /// block jump to the CFG entry. The builder must still be in the entry block.
    fn create_blocks(&mut self, function: FunctionValue<'ctx>, cfg: &CfGraph) -> Result<(), BuilderError> {
        for i in 0..cfg.num_blocks() {
            let block = self
                .context
                .append_basic_block(function, &format!("bb{i}"));
            self.blocks.insert(BlockId(i), block);
        }
        self.builder.build_unconditional_branch(self.blocks[&cfg.entry()])?;

        Ok(())
    }

    /// Reads the current value of a variable.
    fn load(&self, var: &str) -> Result<IntValue<'ctx>, BuilderError> {
        let value = self
            .builder
            .build_load(self.context.i64_type(), self.variables[var], var)?;
        Ok(value.into_int_value())
    }

    /// Translates an arithmetic expression into its equivalent LLVM integer value.
    ///
    /// Recursively translates operands and generates the corresponding LLVM
    /// instructions for arithmetic operations.
    fn translate_arith(&self, expr: &ArithExpr) -> Result<IntValue<'ctx>, BuilderError> {
        let i64_type = self.context.i64_type();
        match expr {
            ArithExpr::Num(n) => Ok(i64_type.const_int(*n as u64, true)),
            ArithExpr::Var(x) => self.load(x),
            ArithExpr::Add(e1, e2) => {
                let lhs = self.translate_arith(e1)?;
                let rhs = self.translate_arith(e2)?;
                self.builder.build_int_add(lhs, rhs, "add")
            }
            ArithExpr::Sub(e1, e2) => {
                let lhs = self.translate_arith(e1)?;
                let rhs = self.translate_arith(e2)?;
                self.builder.build_int_sub(lhs, rhs, "sub")
            }
            ArithExpr::Mul(e1, e2) => {
                let lhs = self.translate_arith(e1)?;
                let rhs = self.translate_arith(e2)?;
                self.builder.build_int_mul(lhs, rhs, "mul")
            }
        }
    }

    /// Translates a boolean expression into its equivalent LLVM boolean value.
    ///
    /// Recursively translates operands and generates the corresponding LLVM
    /// instructions for logical operations and integer comparisons.
    fn translate_bool(&self, expr: &BoolExpr) -> Result<IntValue<'ctx>, BuilderError> {
        let bool_type = self.context.bool_type();
        match expr {
            BoolExpr::True => Ok(bool_type.const_int(1, false)),
            BoolExpr::False => Ok(bool_type.const_int(0, false)),
            BoolExpr::Not(inner) => {
                let value = self.translate_bool(inner)?;
                self.builder.build_not(value, "not")
            }
            BoolExpr::And(e1, e2) => {
                let lhs = self.translate_bool(e1)?;
                let rhs = self.translate_bool(e2)?;
                self.builder.build_and(lhs, rhs, "and")
            }
            BoolExpr::Lt(e1, e2) => {
                let lhs = self.translate_arith(e1)?;
                let rhs = self.translate_arith(e2)?;
                self.builder.build_int_compare(IntPredicate::SLT, lhs, rhs, "lt")
            }
        }
    }

    /// Translates a basic statement into LLVM instructions.
    ///
    /// Returns the translated boolean value for condition statements,
    /// or 'None' for assignments and skip statements.
    fn translate_stmt(&self, stmt: &BasicStmt) -> Result<Option<IntValue<'ctx>>, BuilderError> {
        match stmt {
            BasicStmt::Assign(var, arith_expr) => {
                let value = self.translate_arith(&arith_expr)?;
                self.builder.build_store(self.variables[var], value)?;
                Ok(None)
            }
            BasicStmt::Condition(bool_expr) => {
                Ok(Some(self.translate_bool(bool_expr)?))
            }
            BasicStmt::Skip => {
                Ok(None)
            }
        }
    }

    /// Translates a CFG block into its corresponding LLVM basic block.
    ///
    /// Translates its statements and generates the appropriate terminator
    /// instruction based on the block's condition and successors.
    fn translate_block(&self, id: BlockId, prog: &Prog, cfg: &CfGraph) -> Result<(), Box<dyn Error>> {
        self.builder.position_at_end(self.blocks[&id]);

        let mut condition = None;
        for stmt in &cfg.block(id).stmts {
            if let Some(cond) = self.translate_stmt(stmt)? {
                condition = Some(cond);
            }
        }

        match (condition, cfg.successors(id)) {
            (Some(cond), [successor_true, successor_false]) => {
                self.builder.build_conditional_branch(
                    cond,
                    self.blocks[successor_true],
                    self.blocks[successor_false],
                )?;
            }
            (None, [next]) => {
                self.builder.build_unconditional_branch(self.blocks[next])?;
            }
            (None, []) if id == cfg.exit() => {
                let result = self.load(&prog.output)?;
                self.builder.build_return(Some(&result))?;
            }
            _ => return Err(format!("malformed CFG at block {}", id.0).into()),
        }

        Ok(())
    }

    /// Generates LLVM IR for the given MiniImp program and CFG.
    ///
    /// Declares the LLVM function, creates and connects the basic blocks,
    /// translates the CFG, and verifies the generated module.
    pub fn generate(&mut self, prog: &Prog, cfg: &CfGraph) -> Result<(), Box<dyn Error>> {
        // Declare the LLVM function.
        let function = self.declare_function();

        // Create the entry block and initialize program variables.
        self.build_entry_block(function, prog, cfg)?;

        // Create an empty LLVM basic block for each CFG block.
        self.create_blocks(function, cfg)?;

        // Translate each CFG block.
        for i in 0..cfg.num_blocks() {
            self.translate_block(BlockId(i), prog, cfg)?;
        }

        // Verify the generated LLVM function.
        self.module.verify()?;

        Ok(())
    }

    /// Runs the specified LLVM optimization passes on the module.
    ///
    /// Configures the native target, creates the corresponding target machine,
    /// sets the module's target triple and data layout, and executes the passes.
    ///
    /// 'passes' must contain a valid LLVM pass pipeline specification,
    /// such as 'mem2reg'. LLVM parses the specification and returns
    /// an error if the pipeline contains unknown passes or invalid syntax.
    pub fn optimize(&self, passes: &str) -> Result<(), Box<dyn Error>> {
        // Initialize LLVM support for the native target.
        Target::initialize_native(&InitializationConfig::default())?;

        // Retrieve the target triple (architecture, producer, operating system) and corresponding LLVM target.
        let triple = TargetMachine::get_default_triple();
        let target = Target::from_triple(&triple).map_err(|e| e.to_string())?;

        // Create a target machine with the default configuration.
        let machine = target
            .create_target_machine(
                &triple,
                "generic",
                "",
                OptimizationLevel::Default,
                RelocMode::Default,
                CodeModel::Default,
            )
            .ok_or("cannot create the target machine")?;

        // Configure the module for the native target.
        self.module.set_triple(&triple);
        self.module.set_data_layout(&machine.get_target_data().get_data_layout());

        // Run the requested optimization passes on the module.
        self.module
            .run_passes(passes, &machine, PassBuilderOptions::create())
            .map_err(|e| e.to_string())?;

        Ok(())
    }

    /// Writes the LLVM IR of the module to a file.
    pub fn write_to_file(&self, path: &Path) -> Result<(), Box<dyn Error>> {
        self.module.print_to_file(path).map_err(|e| e.to_string())?;
        Ok(())
    }

}

/// Generates LLVM IR for the given MiniImp program and CFG.
///
/// Translates the CFG, promotes local variables to SSA form using `mem2reg`,
/// optionally applies additional optimization passes, and writes the
/// resulting LLVM IR to the specified file.
pub fn generate_llvm(prog: &Prog, cfg: &CfGraph, extra_passes: Option<&str>, path: &Path,) -> Result<(), Box<dyn Error>> {
    let context = Context::create();
    let mut codegen = LLVMCodeGen::new(&context);

    // Generate LLVM IR from the CFG.
    codegen.generate(prog, cfg)?;

    // Mandatory pass: promote variables to SSA registers.
    codegen.optimize("mem2reg")?;

    // Optional additional optimizations.
    if let Some(passes) = extra_passes {
        codegen.optimize(passes)?;
    }

    codegen.write_to_file(path)?;

    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_utils::*;
    use inkwell::OptimizationLevel;
    use crate::ast::Cmd;
    // ---------- helpers ----------

    fn build_cfg(program: &Prog, maximal: bool) -> CfGraph {
        let cfg = CfGraph::from_ast_minimal(&program.body);
        if maximal {
            cfg.to_maximal_blocks()
        } else {
            cfg
        }
    }

    /// Compiles the program and runs it on 'input' with the LLVM JIT.
    fn run(program: &Prog, maximal: bool, passes: Option<&str>, input: i64) -> i64 {
        let cfg = build_cfg(program, maximal);
        let context = Context::create();
        let mut codegen = LLVMCodeGen::new(&context);
        codegen.generate(program, &cfg).unwrap();
        if let Some(passes) = passes {
            codegen.optimize(passes).unwrap();
        }

        let engine = codegen
            .module
            .create_jit_execution_engine(OptimizationLevel::None)
            .unwrap();

        // Safety: the signature matches `i64 func(i64)`.
        let result = unsafe {
            let function = engine
                .get_function::<unsafe extern "C" fn(i64) -> i64>("func")
                .unwrap();
            function.call(input)
        };
        result
    }

    /// Checks every (input, expected) pair with both block sizes (minimal or maximal),
    /// without passes, with mem2reg and with O2.
    fn check(program: &Prog, cases: &[(i64, i64)]) {
        for maximal in [false, true] {
            for passes in [None, Some("mem2reg"), Some("default<O2>")] {
                for &(input, expected) in cases {
                    assert_eq!(
                        run(program, maximal, passes, input),
                        expected,
                        "input = {input}, maximal = {maximal}, passes = {passes:?}"
                    );
                }
            }
        }
    }

    /// Returns the textual IR of the program after mem2reg.
    fn ir_after_mem2reg(program: &Prog, maximal: bool) -> String {
        let cfg = build_cfg(program, maximal);
        let context = Context::create();
        let mut codegen = LLVMCodeGen::new(&context);
        codegen.generate(program, &cfg).unwrap();
        codegen.optimize("mem2reg").unwrap();
        codegen.module.print_to_string().to_string()
    }

    /// Sum of the integers from 1 to 'in'.
    fn sum_program() -> Prog {
        prog(
            "s",
            seq(
                seq(assign("i", num(1)), assign("s", num(0))),
                while_(
                    lt(var("i"), add(var("in"), num(1))),
                    bracket(seq(
                        assign("s", add(var("s"), var("i"))),
                        assign("i", add(var("i"), num(1))),
                    )),
                ),
            ),
        )
    }

    // ---------- tests ----------

    #[test]
    fn arithmetic_with_negative_numbers() {
        // out := in * in - 2 * in + (-5)
        let program = prog(
            "out",
            assign(
                "out",
                add(
                    sub(mul(var("in"), var("in")), mul(num(2), var("in"))),
                    num(-5),
                ),
            ),
        );
        check(&program, &[(7, 30), (0, -5), (-3, 10)]);
    }

    #[test]
    fn subtraction_keeps_operand_order() {
        // out = in - 10
        let program = prog("out", assign("out", sub(var("in"), num(10))));
        check(&program, &[(3, -7), (15, 5)]);
    }

    #[test]
    fn if_takes_the_correct_branch() {
        // if in < 10 then
        //     out := in + 1
        // else
        //     out := in - 1
        // return out
        let program = prog(
            "out",
            if_(
                lt(var("in"), num(10)),
                assign("out", add(var("in"), num(1))),
                assign("out", sub(var("in"), num(1))),
            ),
        );
        check(&program, &[(4, 5), (9, 10), (10, 9)]);
    }

    #[test]
    fn not_and_and() {
        // out is 1 if 0 <= in < 10, otherwise 0
        let program = prog(
            "out",
            if_(
                and(not(lt(var("in"), num(0))), lt(var("in"), num(10))),
                assign("out", num(1)),
                assign("out", num(0)),
            ),
        );
        check(&program, &[(-1, 0), (0, 1), (9, 1), (10, 0)]);
    }

    #[test]
    fn while_loop() {
        check(&sum_program(), &[(-3, 0), (0, 0), (1, 1), (4, 10), (100, 5050)]);
    }

    #[test]
    fn input_can_be_updated_and_used_as_output() {
        // while in < 0 do
        //     in := in + 1
        // return in
        let program = prog(
            "in",
            while_(lt(var("in"), num(0)), assign("in", add(var("in"), num(1)))),
        );
        check(&program, &[(-3, 0), (0, 0), (5, 5)]);
    }

    #[test]
    fn nested_while_loops() {
        // count := 0; i := 0
        // while i < in do
        //     j := 0
        //     while j < i do
        //         count := count + 1
        //         j := j + 1
        //     i := i + 1
        // return count
        let program = prog(
            "count",
            seq(
                seq(assign("count", num(0)), assign("i", num(0))),
                while_(
                    lt(var("i"), var("in")),
                    bracket(seq(
                        seq(
                            assign("j", num(0)),
                            while_(
                                lt(var("j"), var("i")),
                                bracket(seq(
                                    assign("count", add(var("count"), num(1))),
                                    assign("j", add(var("j"), num(1))),
                                )),
                            ),
                        ),
                        assign("i", add(var("i"), num(1))),
                    )),
                ),
            ),
        );
        check(&program, &[(0, 0), (1, 0), (5, 10)]);
    }

    // ---------- mixed control structures ----------

    #[test]
    fn if_inside_while() {
        // i := 0; s := 0
        // while i < in do
        //     if i < 3 then
        //         s := s + 1
        //     else
        //         s := s + 10
        //     i := i + 1
        // return s
        let program = prog(
            "s",
            seq(
                seq(assign("i", num(0)), assign("s", num(0))),
                while_(
                    lt(var("i"), var("in")),
                    bracket(seq(
                        if_(
                            lt(var("i"), num(3)),
                            assign("s", add(var("s"), num(1))),
                            assign("s", add(var("s"), num(10))),
                        ),
                        assign("i", add(var("i"), num(1))),
                    )),
                ),
            ),
        );
        check(&program, &[(0, 0), (2, 2), (3, 3), (5, 23)]);
    }

    #[test]
    fn while_inside_one_branch() {
        // out := 0
        // if in < 0 then
        //     skip
        // else
        //     while out < in do
        //         out := out + 2
        // return out
        let program = prog(
            "out",
            seq(
                assign("out", num(0)),
                if_(
                    lt(var("in"), num(0)),
                    Cmd::Skip,
                    while_(
                        lt(var("out"), var("in")),
                        assign("out", add(var("out"), num(2))),
                    ),
                ),
            ),
        );
        check(&program, &[(-4, 0), (0, 0), (4, 4), (5, 6)]);
    }

    #[test]
    fn consecutive_while_loops() {
        // a := 0
        // while a < in do
        //     a := a + 1
        // b := a
        // while 0 < a do
        //     b := b + 2
        //     a := a - 1
        // return b
        let program = prog(
            "b",
            seq(
                seq(
                    assign("a", num(0)),
                    while_(lt(var("a"), var("in")), assign("a", add(var("a"), num(1)))),
                ),
                seq(
                    assign("b", var("a")),
                    while_(
                        lt(num(0), var("a")),
                        bracket(seq(
                            assign("b", add(var("b"), num(2))),
                            assign("a", sub(var("a"), num(1))),
                        )),
                    ),
                ),
            ),
        );
        check(&program, &[(-2, 0), (0, 0), (4, 12)]);
    }

    #[test]
    fn code_after_if_join() {
        // if in < 0 then
        //     x := 0 - in
        // else
        //     x := in
        // out := x * 2
        // return out
        let program = prog(
            "out",
            seq(
                if_(
                    lt(var("in"), num(0)),
                    assign("x", sub(num(0), var("in"))),
                    assign("x", var("in")),
                ),
                assign("out", mul(var("x"), num(2))),
            ),
        );
        check(&program, &[(-3, 6), (0, 0), (4, 8)]);
    }

    // ---------- skip ----------

    #[test]
    fn program_made_of_skip() {
        check(&prog("in", Cmd::Skip), &[(-1, -1), (42, 42)]);
    }

    #[test]
    fn skip_in_then_branch() {
        // if in < 0 then
        //     skip
        // else
        //     in := in + 100
        // return in
        let program = prog(
            "in",
            if_(
                lt(var("in"), num(0)),
                Cmd::Skip,
                assign("in", add(var("in"), num(100))),
            ),
        );
        check(&program, &[(-1, -1), (1, 101)]);
    }

    #[test]
    fn skip_in_else_branch() {
        // if in < 0 then
        //     in := 0
        // else
        //     skip
        // return in
        let program = prog(
            "in",
            if_(lt(var("in"), num(0)), assign("in", num(0)), Cmd::Skip),
        );
        check(&program, &[(-5, 0), (7, 7)]);
    }

    #[test]
    fn skip_in_both_branches() {
        // if in < 0 then
        //     skip
        // else
        //     skip
        // return in
        let program = prog("in", if_(lt(var("in"), num(0)), Cmd::Skip, Cmd::Skip));
        check(&program, &[(-3, -3), (3, 3)]);
    }

    // ---------- variable updated in only one branch ----------

    #[test]
    fn variable_updated_in_one_branch() {
        // x := 1
        // if in < 0 then
        //     x := 2
        // else
        //     skip
        // out := x
        // return out
        let program = prog(
            "out",
            seq(
                seq(
                    assign("x", num(1)),
                    if_(lt(var("in"), num(0)), assign("x", num(2)), Cmd::Skip),
                ),
                assign("out", var("x")),
            ),
        );
        check(&program, &[(-1, 2), (0, 1)]);
    }

    // ---------- booleans ----------

    /// `if guard then out := 1 else out := 2`
    fn choose(guard: BoolExpr) -> Prog {
        // if guard then
        //     out := 1
        // else
        //     out := 2
        // return out
        prog("out", if_(guard, assign("out", num(1)), assign("out", num(2))))
    }

    #[test]
    fn boolean_constants() {
        check(&choose(BoolExpr::True), &[(0, 1)]);
        check(&choose(BoolExpr::False), &[(0, 2)]);
    }

    #[test]
    fn double_negation() {
        let program = choose(not(not(lt(var("in"), num(0)))));
        check(&program, &[(-1, 1), (1, 2)]);
    }

    #[test]
    fn nested_and() {
        let guard = and(
            and(lt(num(0), var("in")), lt(var("in"), num(10))),
            and(BoolExpr::True, not(BoolExpr::False)),
        );
        check(&choose(guard), &[(0, 2), (5, 1), (10, 2)]);
    }

    #[test]
    fn while_with_false_guard() {
        let program = prog("in", while_(BoolExpr::False, assign("in", num(99))));
        check(&program, &[(5, 5)]);
    }

    // ---------- names also used in the IR ----------

    #[test]
    fn variables_named_like_ir_identifiers() {
        // entry := in + 1
        // add := entry + entry
        // bb0 := add + entry
        // out := bb0
        // return out
        let program = prog(
            "out",
            seq(
                seq(
                    assign("entry", add(var("in"), num(1))),
                    assign("add", add(var("entry"), var("entry"))),
                ),
                seq(
                    assign("bb0", add(var("add"), var("entry"))),
                    assign("out", var("bb0")),
                ),
            ),
        );
        check(&program, &[(-1, 0), (2, 9)]);
    }

    // ---------- SSA form ----------

    #[test]
    fn mem2reg_produces_ssa_form() {
        for maximal in [false, true] {
            let ir = ir_after_mem2reg(&sum_program(), maximal);

            assert!(!ir.contains(" alloca "), "{ir}");
            assert!(!ir.contains(" load "), "{ir}");
            assert!(!ir.contains("store "), "{ir}");
            assert!(ir.contains(" phi "), "{ir}");
        }
    }

}