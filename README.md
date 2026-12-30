# mini-lang-rs
A Rust project implementing two small programming languages, **MiniImp** and **MiniFun**, each with its own interpreter and language-processing pipeline.

**MiniImp** supports both interpretation and compilation to native code through LLVM, while **MiniFun** is implemented as an interpreter with support for basic type checking and Hindley–Milner type inference.

The project is organized as a Cargo workspace containing two independent crates, one for each language.

## Table of Contents

- [Usage](#usage)
  - [Building](#building)
  - [Dependencies](#dependencies)
  - [Running MiniImp](#running-miniimp)
  - [Running MiniFun](#running-minifun)
- [MiniImp](#miniimp)
  - [MiniImp Syntax](#miniimp-syntax)
  - [MiniImp Parser Implementation](#miniimp-parser-implementation)
  - [MiniImp Operational Semantics](#miniimp-operational-semantics)
  - [Control-Flow Graph](#control-flow-graph)
    - [Minimal Blocks](#minimal-blocks)
    - [Maximal Blocks](#maximal-blocks)
  - [Dataflow Analysis](#dataflow-analysis)
    - [Defined Variables Analysis](#defined-variables-analysis)
    - [Live Variable Analysis](#live-variable-analysis)
    - [Reaching Definitions Analysis](#reaching-definitions-analysis)
  - [Optimizations](#optimizations)
    - [Undefined Variable Check](#undefined-variable-check)
    - [Constant Propagation and Constant Folding](#constant-propagation-and-constant-folding)
    - [Dead Store Elimination](#dead-store-elimination)
  - [LLVM Code Generation](#llvm-code-generation)
    - [CFG Translation](#cfg-translation)
    - [Basic Block Granularity](#basic-block-granularity)
    - [Stack-to-SSA Conversion](#stack-to-ssa-conversion)
    - [Verification and Optimizations](#verification-and-optimizations)
- [MiniFun](#minifun)
  - [MiniFun Syntax](#minifun-syntax)
  - [MiniFun Parser Implementation](#minifun-parser-implementation)
  - [MiniFun Operational Semantics](#minifun-operational-semantics)
  - [MiniFun Type Checking](#minifun-type-checking)
    - [MiniFun Type System](#minifun-type-system)
    - [Basic Typechecker](#basic-typechecker)
      - [Type Rules](#type-rules)
      - [Implementation Details](#implementation-details)
    - [Hindley-Milner Typechecker](#hindley-milner-typechecker)
      - [Inference Rules](#inference-rules)
      - [Implementation Details](#implementation-details-1)
- [Testing](#testing)
  - [Running Tests](##running-tests)

## Usage

### Dependencies

The project relies on the following external Rust libraries:

- **Pest** (2.8.6): a Parsing Expression Grammar (PEG) parser generator, used by both MiniImp and MiniFun to parse source programs.
- **pest_derive** (2.8.6): provides the procedural macros used to derive Pest parsers from grammar files.
- **Inkwell** (0.11): a Rust wrapper for the LLVM API, used by MiniImp for LLVM IR generation. The llvm21-1 feature enables compatibility with LLVM 21.1.

**LLVM** 21.1 is also required to build and use MiniImp's compilation backend.

### Building

Build both compilers in release mode:

```bash
cargo build --release --workspace
```

This generates the following executables in `target/release/`:

- `miniimp`
- `minifun`

### Running MiniImp

MiniImp supports two execution modes through:

- **Interpretation**: interprets the source program using its operational semantics.
- **Compilation**: compiles the source program to LLVM IR, generates an object file, and links it with a C wrapper.

Interpret a program:
```bash
cargo run --release -p miniimp -- run <file> <input>
```

Compile a program:
```bash
cargo run --release -p miniimp -- compile <file>
```

Compilation generates three files three files in the `miniimp/build/` directory:

- .ll: generated LLVM IR.
- .o: compiled object file.
- .out: executable linked with the C wrapper.

Run the resulting executable and provide the input through standard input:
```bash
./miniimp/<file>.out
```

Both execution modes support the --blocks option to select the CFG representation:

- minimal
- maximal (default)

For example:

```bash
cargo run --release -p miniimp -- compile <file> --blocks minimal
```
```bash
cargo run --release -p miniimp -- run <file> <input> --blocks maximal
```

Example source files are available in miniimp/examples/. They use the .imp extension by convention, but the compiler does not enforce any specific file extension. Any plain text file containing valid MiniFun code can be used as input.

The examples can be executed with different input values using the `run_all_examples.sh` script, which runs each program in both interpreted and compiled modes and checks the results against the expected outputs. The script supports both minimal and maximal CFG representations.

### Running MiniFun

Run the MiniFun compiler on a source file:

```bash
cargo run --release -p minifun -- <file>
```

By default, MiniFun uses the Hindley–Milner typechecker. You can explicitly select either typechecker using the --typechecker option:

```bash
cargo run --release -p minifun -- <file> --typechecker hm
cargo run --release -p minifun -- <file> --typechecker basic
```

Alternatively, execute the compiled binary:

```bash
./target/release/minifun <file> --typechecker hm
```

Example source files are available in minifun/examples/. They use the .fun extension by convention, but the compiler does not enforce any specific file extension. Any plain text file containing valid MiniFun code can be used as input.

## MiniImp

MiniImp is a simple imperative language supporting arithmetic and boolean expressions, variable assignments, sequential composition and control-flow constructs.

### MiniImp Syntax

```text
<Prog> ::= def main with input <Var> output <Var> as <Cmd>

<Cmd> ::= (<Cmd>)
        | skip
        | <Var> := <ArithExpr>
        | <Cmd>; <Cmd>
        | if <BoolExpr> then <Cmd> else <Cmd>
        | while <BoolExpr> do <Cmd>

<ArithExpr> ::= <Int>
              | <Var>
              | <ArithExpr> + <ArithExpr>
              | <ArithExpr> - <ArithExpr>
              | <ArithExpr> * <ArithExpr>
              | (-<Int>)

<BoolExpr> ::= true
             | false
             | not <BoolExpr>
             | <BoolExpr> and <BoolExpr>
             | <ArithExpr> < <ArithExpr>
             | (<BoolExpr>)
```

Keep the following rules in mind when writing MiniImp programs to avoid syntax errors:

- **Statement separation**: Use ; to separate consecutive statements. Do not place a semicolon after the last statement of a parenthesized block unless it is followed by another statement.

- **Multiple statements in a block**: When the body of an if or while contains multiple statements, enclose them in parentheses.

- **Single-statement bodies**: Parentheses are optional when the body of an if or while consists of a single statement.

- **Nested statements**: When a loop or conditional is followed by another statement in the same block, separate them with ;.

- **If-else**: Both then and else branches are mandatory. Use skip when a branch does not need to perform any operation.

- **Negative integers**: Write negative integer literals using parentheses, e.g. (-5).

- **Boolean expressions**: Use not and and for logical negation and conjunction. Comparisons currently support only <.

### MiniImp Parser Implementation

MiniImp uses Pest, a Parsing Expression Grammar (PEG) parser generator for Rust, to parse source programs and construct their corresponding Abstract Syntax Tree (AST).

The grammar is defined in `miniimp/src/parser/grammar.pest`, while the parser implementation is responsible for translating Pest's parse tree into the language-specific AST.

The parser handles:

- **Arithmetic expressions**: integer literals, variables, addition, subtraction and multiplication, respecting operator precedence.
- **Boolean expressions**: boolean literals, logical negation, conjunction and less-than comparisons.
- **Commands: assignments**, sequential composition, conditionals, loops and skip.
- **Program declarations**: extracts the input and output variables and constructs the complete Prog representation.

The parse_program function serves as the main entry point, returning an AST representing the parsed program or None if parsing fails.


### MiniImp Operational Semantics

MiniImp uses a big-step operational semantics to describe how expressions are evaluated and how commands transform the program memory.

The evaluation relations are defined as follows:

- $\langle \sigma, e \rangle \longrightarrow_e n$: arithmetic expression $e$ evaluates to integer $n$ in memory $\sigma$.
- $\langle \sigma, b \rangle \longrightarrow_b v$: boolean expression $b$ evaluates to boolean value $v$ in memory $\sigma$.
- $\langle \sigma, c \rangle \longrightarrow_c \sigma'$: command $c$, executed in memory $\sigma$, produces the resulting memory $\sigma'$.

Here, $\sigma$ represents the program memory, mapping variables to integer values. The notation $\sigma[x \mapsto n]$ denotes the memory obtained by associating value $n$ with variable $x$.

#### Arithmetic Expressions

The rules describe the evaluation of integer literals, variables and arithmetic operations.

$$
\begin{gathered}
\text{Num}\quad
\frac{}{\langle \sigma,n\rangle\longrightarrow_e n}
\qquad
\text{Var}\quad
\frac{}{\langle \sigma,x\rangle\longrightarrow_e \sigma(x)}
\qquad
\text{Plus}\quad
\frac{
\langle \sigma,e_1\rangle\longrightarrow_e n_1
\qquad
\langle \sigma,e_2\rangle\longrightarrow_e n_2
}{
\langle \sigma,e_1+e_2\rangle
\longrightarrow_e n_1\ \mathcal{O}(+)\ n_2
}
\end{gathered}
$$

$$
\begin{gathered}
\text{Minus}\quad
\frac{
\langle \sigma,e_1\rangle\longrightarrow_e n_1
\qquad
\langle \sigma,e_2\rangle\longrightarrow_e n_2
}{
\langle \sigma,e_1-e_2\rangle
\longrightarrow_e n_1\ \mathcal{O}(-)\ n_2
}
\qquad
\text{Mult}\quad
\frac{
\langle \sigma,e_1\rangle\longrightarrow_e n_1
\qquad
\langle \sigma,e_2\rangle\longrightarrow_e n_2
}{
\langle \sigma,e_1e_2\rangle
\longrightarrow_e n_1\ \mathcal{O}(\cdot) \ n_2
}
\end{gathered}
$$

#### Boolean Expression

$$
\text{True}\quad
\frac{}{\langle \sigma,\text{true}\rangle\longrightarrow_b\text{true}}
\qquad
\text{False}\quad
\frac{}{\langle \sigma,\text{false}\rangle\longrightarrow_b\text{false}}
$$

$$
\text{And}\quad
\frac{
\langle \sigma,b_1\rangle\longrightarrow_b v_1
\qquad
\langle \sigma,b_2\rangle\longrightarrow_b v_2
}{
\langle \sigma,b_1\text{ and }b_2\rangle
\longrightarrow_b v_1\ \mathcal{O}(\text{and})\ v_2
}
\qquad
\text{Not}\quad
\frac{
\langle \sigma,b\rangle\longrightarrow_b v
}{
\langle \sigma,\text{not }b\rangle
\longrightarrow_b\ \mathcal{O}(\text{not})\ v
}
$$

$$
\text{Lt}\quad
\frac{
\langle \sigma,e_1\rangle\longrightarrow_e n_1
\qquad
\langle \sigma,e_2\rangle\longrightarrow_e n_2
}{
\langle \sigma,e_1 \lt e_2\rangle
\longrightarrow_b n_1\mathcal{O}(\lt)n_2
}
$$

#### Commands

Commands describe how program execution modifies memory.

$$\text{Skip}\quad \frac{}{\langle \sigma,\text{skip}\rangle\longrightarrow_c\sigma}
\qquad
\text{Assign}\quad \frac{\langle \sigma,e\rangle\longrightarrow_e n}{\langle \sigma,x:=e\rangle\longrightarrow_c\sigma[x\mapsto n]}
$$  

$$\text{Seq}\quad \frac{\langle \sigma,c_1\rangle\longrightarrow_c\sigma_1 \qquad \langle \sigma_1,c_2\rangle\longrightarrow_c\sigma_2}{\langle \sigma,c_1;c_2\rangle\longrightarrow_c\sigma_2}$$

$$\text{IfTrue}\quad \frac{\langle \sigma,b\rangle\longrightarrow_b\text{true} \qquad \langle \sigma,c_1\rangle\longrightarrow_c\sigma_1}{\langle \sigma,\text{if }b\text{ then }c_1\text{ else }c_2\rangle\longrightarrow_c\sigma_1}
\qquad
$$

$$\text{IfFalse}\quad \frac{\langle \sigma,b\rangle\longrightarrow_b\text{false} \qquad \langle \sigma,c_2\rangle\longrightarrow_c\sigma_2}{\langle \sigma,\text{if }b\text{ then }c_1\text{ else }c_2\rangle\longrightarrow_c\sigma_2}$$

$$\text{WhileTrue}\quad \frac{\langle \sigma,b\rangle\longrightarrow_b\text{true} \qquad \langle \sigma,c;\text{ while }b\text{ do }c\rangle\longrightarrow_c\sigma_1}{\langle \sigma,\text{while }b\text{ do }c\rangle\longrightarrow_c\sigma_1}$$

$$\text{WhileFalse}\quad \frac{\langle \sigma,b\rangle\longrightarrow_b\text{false}}{\langle \sigma,\text{while }b\text{ do }c\rangle\longrightarrow_c\sigma}$$

MiniImp example:

```text
def main with input n output result as
    result := 1;
    while 0 < n do
    result := result * n;
    n := n - 1
   ```

### Control-Flow Graph

MiniImp supports the construction of Control Flow Graphs (CFGs) from its Abstract Syntax Tree (AST).

A CFG is a directed graph representing the possible execution paths of a program. It is defined by the tuple $(N, next, i, f, code)$, where:

- $N$ is the set of basic blocks.
- $next$ is the control-flow relation between blocks.
- $i$ is the entry block.
- $f$ is the exit block.
- $code$ associates each block with its sequence of instructions.

Both minimal and maximal blocks use the same `BasicBlock` data structure, which stores a `Vec<BasicStmt>`. A `BasicBlock` can therefore contain:
- One statement, in a CFG with minimal blocks.
- One or more statements, in a CFG with maximal blocks, where consecutive statements are grouped into the same block.
  
The `BasicStmt` type represents the elementary instructions:
- `Skip`: a no-operation instruction, also used to represent control-flow joins.
- `Assign`: an assignment statement.
- `Condition`: a boolean expression used to control branching.

#### Minimal Blocks

The CFG is initially constructed using minimal blocks, where each block contains exactly one elementary statement.

The graph is generated recursively from the AST:

- **Skip** and **Assign**: each command produces a single block containing the corresponding statement.
- **Sequential composition**: the exit block of the first command is connected to the entry block of the second command.
- **Conditional**: a condition block is created and connected to the entry blocks of both branches. The branches converge into a common Skip block, representing their join point.
- **While loop**: a condition block is connected to the loop body and to an exit Skip block. The exit of the body is connected back to the condition block, forming a back-edge.

An additional Skip block is introduced as the CFG entry point.

#### Maximal Blocks

A CFG with minimal blocks can be transformed into one with maximal blocks by repeatedly merging consecutive blocks whenever the control-flow structure allows it.

Two blocks can be merged when the target block:
- Is not the entry block.
- Has exactly one predecessor.
- Has a predecessor that is not the entry block and has exactly one successor.

The statements of the merged blocks are concatenated in the same `Vec<BasicStmt>`. This process continues until no further merge is possible.

As a result, each block contains a maximal sequence of statements that can be executed consecutively without branching.

### Dataflow Analysis

MiniImp implements three dataflow analyses over the control-flow graph (CFG). Each analysis computes information at the entry and exit of every basic block by propagating facts through the graph until a fixpoint is reached.

All analyses support both minimal and maximal CFG representations.

#### Defined Variables Analysis

Defined Variables Analysis is a forward must-analysis that computes the set of variables that have been defined at each program point. For each basic block, it maintains two sets:
- $Def_{in}(b)$: variables defined at the beginning of the block. 
- $Def_{out}(b)$: variables defined at the end of the block.
  
The analysis uses the following transfer equations:

$$
Def_{in}(b) = \bigcap_{p \in pred(b)} Def_{out}(p)
$$
$$
Def_{out}(b) = Def_{in}(b) \cup Gen(b)
$$

where $Gen(b)$ contains the variables defined within the block. At control-flow joins, a variable is considered defined only if it has been defined along every incoming path. The initial set of the entry block contains the program's input variable.

#### Live Variable Analysis

Live Variables Analysis is a backward may-analysis that computes the set of variables whose current values may be used in the future before being overwritten. A variable is considered _live_ at a given program point if its current value may be needed later; otherwise, it is considered _dead_.

For each basic block, it maintains two sets:

- $Live_{in}(b)$: variables that are live at the beginning of the block.
- $Live_{out}(b)$: variables that are live at the end of the block.
  
The analysis propagates information backwards, from successor blocks to predecessor blocks, using the following transfer equations:

$$
Live_{out}(b) = \bigcup_{s \in succ(b)} Live_{in}(s)
$$
$$
Live_{in}(b) = Gen(b) \cup (Live_{out}(b) \setminus Kill(b))
$$

where:

- $Gen(b)$ contains the variables used before being assigned within the block.
- $Kill(b)$ contains the variables assigned within the block.

At control-flow branches, a variable is considered _live_ if it may be needed along at least one successor path. The $Live_{out}$ set of the exit block is initialized with the program's output variable. The analysis iterates until a fixpoint is reached.


#### Reaching Definitions Analysis

Reaching Definitions Analysis is a forward may-analysis that computes which variable definitions may reach each program point without being overwritten. Each definition corresponds to a variable assignment and is assigned a unique identifier, allowing different assignments to the same variable to be distinguished.

For each basic block, it maintains two sets:
- $Reach_{in}(b)$: definitions that reach the beginning of the block.
- $Reach_{out}(b)$: definitions that reach the end of the block.

The analysis propagates information from predecessor blocks to successor blocks using the following transfer equations:

$$
Reach_{in}(b) = \bigcup_{p \in pred(b)} Reach_{out}(p)
$$
$$
Reach_{out}(b) = Gen(b) \cup (Reach_{in}(b) \setminus Kill(b))
$$

where:

- $Gen(b)$ contains the definitions generated within the block that are not subsequently overwritten in the same block.
- $Kill(b)$ contains all other definitions of the variables assigned within the block, including definitions generated in other blocks and earlier definitions of the same variables.

More formally, let $D$ be the set of all definitions in the program, including the initial definition of the input variable. Then:

$$
Kill(b) =
\left(
\bigcup_{d \in Gen(b)} Defs(var(d))
\right)
\setminus Gen(b)
$$

where:

- $var(d)$ is the variable defined by definition $d$.
- $Defs(v) = \{d \in D \mid var(d) = v\}$ is the set of all definitions of variable $v$.

At control-flow joins, a definition is considered reaching if it may reach the block along at least one incoming path. The $Reach_{in}$ set of the entry block is initialized with the initial definition of the program's input variable. The analysis iterates until a fixpoint is reached.

### Optimizations

MiniImp implements an optimization pipeline that applies several static analyses and transformations to the control-flow graph (CFG) before code generation.

The pipeline consists of three main steps:
1) Undefined Variables Check 
2) Constant Propagation and Constant Folding 
3) Dead Store Elimination

The optimizations are applied in sequence. If potentially undefined variables are detected, the pipeline returns an error instead of proceeding with the transformations.

The pipeline supports both minimal and maximal CFG representations. Maximal blocks are used by default, while the caller can explicitly select the desired representation.

The resulting optimized CFG is passed to the LLVM code generation backend.

#### Undefined Variable Check

Before applying optimizations, MiniImp checks that every variable is assigned before being used and that the program's output variable is assigned along every possible execution path.

This check relies on Defined Variables Analysis, which determines which variables are guaranteed to have been defined at each program point.

If potentially undefined variables are found, the pipeline reports them as a compile-time error.

#### Constant Propagation and Constant Folding

These two optimizations are combined to simplify arithmetic and boolean expressions.

- Constant Propagation replaces variables with known constant values whenever possible.

- Constant Folding evaluates constant expressions at compile time and applies basic algebraic identities to simplify expressions.

Constant propagation relies on Reaching Definitions Analysis to determine whether all definitions of a variable reaching a given program point agree on the same known constant value.

The optimization proceeds as follows:

1) Compute the reaching definitions for the CFG. 
2) Iteratively propagate known constant values through the CFG until a fixpoint is reached. 
3) Rewrite the CFG by substituting known constants and folding arithmetic and boolean expressions.

Boolean expressions are simplified as well, including constant comparisons, negations and conjunctions.

Arithmetic operations that would overflow the i64 range are left unevaluated.

#### Dead Store Elimination

Dead Store Elimination (DSE) removes assignments whose computed values are never used.

This optimization relies on Live Variables Analysis to determine whether the value assigned to a variable may be needed in the future.

An assignment (`x := e`) can be eliminated if `x` is not live immediately after the assignment.

The implementation processes each basic block by scanning its statements in reverse execution order, starting from its $Live_{out}$ set.

- If the assigned variable is live, the assignment is preserved and the variables used in its expression are added to the live set.

- Otherwise, the assignment is replaced with `Skip`.

Conditions are always preserved, and their variables are added to the live set.

The optimization is repeated until no further assignments can be eliminated. This is necessary because removing an assignment may make other assignments dead.

Assignments are replaced with `Skip` rather than removing their basic blocks or statements, preserving the CFG structure.

### LLVM Code Generation

MiniImp includes an LLVM backend implemented using Inkwell, a Rust wrapper for the LLVM API. The backend translates the optimized control-flow graph (CFG) into LLVM Intermediate Representation (IR), which is then used to generate native code.

#### CFG Translation

The code generator translates each MiniImp CFG block into exactly one LLVM basic block. The generated LLVM function has the signature `i64 func(i64)`, taking the program's input as an integer parameter and returning its output.

The translation handles the following MiniImp constructs:

- **Arithmetic expressions**: integer constants, variable reads, addition, subtraction and multiplication.
- **Boolean expressions**: boolean constants, negation, conjunction and signed integer comparisons.
- **Assignments**: the result of an arithmetic expression is stored in the corresponding variable.
- **Control flow**: conditional and unconditional branches are generated according to the CFG successors.
- **Program termination**: the output variable is loaded and returned.

Each LLVM basic block is named `bb{i}`, where `i` is the corresponding CFG block ID.

#### Basic Block Granularity

The backend supports both minimal and maximal CFG representations, since each CFG block is translated into exactly one LLVM basic block.

- **Minimal CFGs** produce a larger number of LLVM basic blocks and unconditional branches.
- **Maximal CFGs** generally produce more compact and readable LLVM IR.

Both representations preserve the program's semantics. The choice of granularity affects the structure of the generated IR, but not the program's behavior.

#### Stack-to-SSA Conversion

The code generator follows the stack-to-SSA approach, delegating SSA construction to LLVM rather than implementing it manually.

Initially, each MiniImp variable is allocated using `alloca i64` in the function's entry block. The input parameter is stored in the corresponding input variable, while subsequent variable accesses are translated as follows:

- **Variable reads** generate load instructions.
- **Assignments** generate store instructions.

After generating the initial IR, the backend runs LLVM's `mem2reg` optimization pass. This pass promotes eligible memory allocations to SSA values, replacing memory operations with direct value definitions and inserting the necessary phi nodes where definitions from different control-flow paths meet.

This approach avoids implementing SSA construction manually, including dominance frontier computation and explicit phi node insertion.

The `mem2reg` pass does not merge basic blocks.

#### Verification and Optimizations

After translating the CFG, the backend verifies the generated LLVM module using LLVM's module verifier. This checks the structural validity of the generated IR.

The backend then applies `mem2reg` as a mandatory pass and can optionally execute additional LLVM optimization passes.

Finally, the resulting LLVM IR is written to a `.ll` file and passed to the native compilation and linking stages to produce an executable.



## MiniFun

MiniFun is a small functional language supporting first-class functions, lambda abstractions, function application, lexical scoping and recursive function definitions.

It also provides two type-checking approaches: a basic type checker and a Hindley-Milner type checker. Either approach can be selected from the command line.

### MiniFun syntax

```text
<Term> ::= <Int>
         | true
         | false
         | <Var>
         | <Term> <BinOp> <Term>
         | <Not> <Term>
         | if <Term> then <Term> else <Term>
         | fun <Var> => <Term>
         | <Term> <Term>
         | let <Var> = <Term> in <Term>
         | letfun <Var> <Var> = <Term> in <Term>
         | (<Term>)

<BinOp> ::= + | - | * | && | <
<Not> ::= ~
```

### MiniFun Parser Implementation

MiniFun also uses Pest to recognize source programs according to a PEG grammar defined in `minifun/src/parser/grammar.pest`.

The parser implements a recursive AST construction process, translating Pest's parse tree into the corresponding Term and Type representations.

The implementation handles:

- **Expression precedence**: correctly parses function applications, unary negation, multiplication, addition, subtraction, comparisons and logical conjunction.
- **Basic expressions**: integer and boolean literals, variables and parenthesized expressions.
- **Control-flow expressions**: conditional expressions using if-then-else.
- **Functions**: lambda abstractions, function applications and recursive function definitions.
- **Variable bindings**: let and letfun expressions.
- **Type annotations**: supports optional parameter type annotations in lambda abstractions and recursive function definitions.

The parse_term function serves as the main entry point, converting a source string into a Term AST or returning None if parsing fails.

### MiniFun Operational Semantics

MiniFun uses a big-step operational semantics to describe the evaluation of expressions.

The evaluation judgment

$$ \rho \vdash t \longrightarrow t' $$

means that term $t$, evaluated in environment $\rho$, produces value $t'$.

The environment maps identifiers to values. The notation $\rho[x \mapsto v]$ denotes the environment obtained by associating value $v$ with variable $x$.

#### Arithmetic and Boolean Expressions

$$
\frac{}{\rho \vdash n \longrightarrow n}
\quad \text{Num}
\qquad
\frac{}{\rho \vdash \text{true} \longrightarrow \text{true}}
\quad \text{True}
\qquad
\frac{}{\rho \vdash \text{false} \longrightarrow \text{false}}
\quad \text{False}
$$

$$
\frac{}{\rho \vdash x \longrightarrow \rho(x)}
\quad \text{Var}
\qquad
\frac{
\rho \vdash t_1 \longrightarrow t_1'
\qquad
\rho \vdash t_2 \longrightarrow t_2'
}{
\rho \vdash t_1\ op\ t_2
\longrightarrow t_1'\ \mathcal{O}(op)\ t_2'
}
\quad \text{Op}
$$

$$
\frac{
\rho \vdash t_1 \longrightarrow \text{true}
\qquad
\rho \vdash t_2 \longrightarrow t_2'
}{
\rho \vdash
\text{if }t_1\text{ then }t_2\text{ else }t_3
\longrightarrow t_2'
}
\quad \text{IfTrue}
$$

$$
\frac{
\rho \vdash t_1 \longrightarrow \text{false}
\qquad
\rho \vdash t_3 \longrightarrow t_3'
}{
\rho \vdash
\text{if }t_1\text{ then }t_2\text{ else }t_3
\longrightarrow t_3'
}
\quad \text{IfFalse}
$$

#### Functions and Bindings

$$
\frac{}{\rho \vdash \text{fun } x \Rightarrow t \Downarrow (x, t, \rho)} \quad \text{Fun}
\qquad
\frac{
\rho \vdash t_1 \longrightarrow t_1'
\qquad
\rho[x \mapsto t_1'] \vdash t_2 \longrightarrow t_2'
}{
\rho \vdash
\text{let }x=t_1\text{ in }t_2
\longrightarrow t_2'
}
\quad \text{Let}
$$

$$
\frac{
\rho \vdash t_1 \longrightarrow (x,t_1',\rho')
\qquad
\rho \vdash t_2 \longrightarrow t_2'
\qquad
\rho'[x \mapsto t_2'] \vdash t_1' \longrightarrow t
}{
\rho \vdash t_1\ t_2 \longrightarrow t
}
\quad \text{FunApp}
$$

$$
\frac{
\rho[f \mapsto (f,x,t_1,\rho)]
\vdash t_2 \longrightarrow t
}{
\rho \vdash
\text{letfun }f\ x=t_1\text{ in }t_2
\longrightarrow t
}
\quad \text{LetFun}
$$

$$
\frac{
\rho \vdash t_1 \longrightarrow (f,x,t_1',\rho')
\qquad
\rho \vdash t_2 \longrightarrow t_2'
\qquad
\rho'[f \mapsto (f,x,t_1',\rho')][x \mapsto t_2']
\vdash t_1' \longrightarrow t
}{
\rho \vdash t_1\ t_2 \longrightarrow t
}
\quad \text{RecFunApp}
$$



MiniFun example:

```text
letfun factorial n : Int -> Int =
    if n < 1 then 1
    else n * factorial (n - 1)
in factorial 5
```

### Minifun Type Checking

#### Minifun Type System

MiniFun supports the following types:

```text
<Type> ::= Int
         | Bool
         | <Type> -> <Type>
         | (<Type>)
```
The type representation supports the following types:

- **Int**: integer values.
- **Bool**: boolean values.
- **Arrow**: function types, representing a mapping from an argument type to a return type.
  - Function types are right-associative. This means that `Int -> Bool -> Int` is equivalent to `Int -> (Bool -> Int)` while `(Int -> Bool) -> Int` it's a different type.

We assume that different types are incompatible, meaning: no subtyping, no implicit casting and distinct types are incompatible.

#### Basic Typechecker
The BasicTypechecker implements a syntax-directed, monomorphic type-checking algorithm.

Its main characteristics are:

- **Monomorphic typing**: each variable has a single, fixed type within a typing context. Type variables and polymorphic type schemes are not supported.
- **Explicit type annotations**: Type annotations are required for lambda parameters and recursive function definitions. In particular, recursive functions must declare their complete function type, including parameter and return types.
    ```text
    fun <Var> : <Type> => <Term>
    
    letfun <Var> <Var> : <Type> = <Term> in <Term>
    ```
- **Syntax-directed checking**: the type of an expression is determined recursively from the types of its subexpressions.
- **No type inference**: the algorithm does not generate type variables or perform unification.

##### Type Rules

The following inference rules formally define the typing behavior of the Basic Typechecker.

We use the typing judgment:

$$
\Gamma \vdash t : T
$$

where:

- $\Gamma$ is the type context, a partial function that maps variables to their types.
- $t$ is a MiniFun term.
- $T$ is the type assigned to the term. 
- The notation $\Gamma, x:T$ denotes the context obtained by extending $\Gamma$ with the binding $x:T$.

######  Integer literals

$$
\frac{}{
\Gamma \vdash n : Int
}
\quad \text{(Num)}
$$

###### Boolean literals

$$
\frac{}{
\Gamma \vdash true : Bool
}
\quad \text{(BoolT)}
$$

$$
\frac{}{
\Gamma \vdash false : Bool
}
\quad \text{(BoolF)}
$$

###### Variables

$$
\frac{
x:T \in \Gamma
}{
\Gamma \vdash x:T
}
\quad \text{(Var)}
$$

###### Operators

- Arithmetic operators:
  - for $op \in \{+, -, *\}$:

$$
\frac{\Gamma \vdash t_1 : \mathrm{Int} \quad \Gamma \vdash t_2 : \mathrm{Int}}{\Gamma \vdash t_1\ \mathrm{op}\ t_2 : \mathrm{Int}} \quad \text{(Arith)}
$$

- Comparison:

$$
\frac{\Gamma \vdash t_1 : \mathrm{Int} \quad \Gamma \vdash t_2 : \mathrm{Int}}{\Gamma \vdash t_1 < t_2 : \mathrm{Bool}} \quad \text{(Lt)}
$$

- Logical AND:

$$
\frac{\Gamma \vdash t_1 : \mathrm{Bool} \quad \Gamma \vdash t_2 : \mathrm{Bool}}{\Gamma \vdash t_1\ \mathrm{and}\ t_2 : \mathrm{Bool}} \quad \text{(And)}
$$

- Logical NOT

$$
\frac{
\Gamma \vdash t:Bool
}{
\Gamma \vdash \sim t:Bool
}
\quad \text{(Not)}
$$

- Conditional

$$
\frac{
\Gamma \vdash t_1:Bool
\qquad
\Gamma \vdash t_2:T
\qquad
\Gamma \vdash t_3:T
}{
\Gamma \vdash
\text{if } t_1 \text{ then } t_2 \text{ else } t_3:T
}
\quad \text{(ITE)}
$$

###### Functions 

- Lambda abstraction

$$
\frac{
\Gamma, x:T_1 \vdash t:T_2
}{
\Gamma \vdash
\text{fun } x:T_1 \Rightarrow t:T_1 \rightarrow T_2
}
\quad \text{(Fun)}
$$

- Function application

$$
\frac{
\Gamma \vdash t_1:T_1 \rightarrow T_2
\qquad
\Gamma \vdash t_2:T_1
}{
\Gamma \vdash t_1\ t_2:T_2
}
\quad \text{(FunApp)}
$$

###### Bindings

- Let binding

$$
\frac{
\Gamma \vdash t_1:T_1
\qquad
\Gamma, x:T_1 \vdash t_2:T_2
}{
\Gamma \vdash
\text{let } x=t_1 \text{ in } t_2:T_2
}
\quad \text{(Let)}
$$

- Recursive function binding

$$
\frac{
\Gamma, f:T_1 \rightarrow T_2, x:T_1
\vdash t_1:T_2
\qquad
\Gamma, f:T_1 \rightarrow T_2
\vdash t_2:T
}{
\Gamma \vdash
\text{letfun } f\ x:T_1 \rightarrow T_2=t_1
\text{ in } t_2:T
}
\quad \text{(LetFun)}
$$

The recursive function is available in its own body, allowing recursive calls. Its parameter is introduced in the same context. The declared return type must match the type obtained by checking the function body.

##### Implementation Details

The Basic Typechecker implements a recursive, syntax-directed algorithm by traversing the MiniFun AST.

Its implementation relies on the following components:

- **Typing context**: represented by `Scope<Type>`, it associates variables with monomorphic types. Context extension supports nested scopes and variable shadowing.

- **Recursive AST traversal**: each AST constructor is handled by a dedicated function that recursively checks its subexpressions and returns their types.

- **Function checking**: lambda abstractions and recursive function definitions use explicit type annotations. Function applications verify that the argument type matches the expected parameter type.

- **Recursive bindings**: when checking a letfun, the function and its parameter are introduced into the context used for the function body, while only the function remains available in the enclosing expression.

- **Error handling**: structured errors distinguish between undefined variables, missing annotations and type mismatches.

#### Hindley Milner Typechecker

The Hindley-Milner Typechecker implements Algorithm W, providing automatic type inference and let-polymorphism.

Unlike the Basic Typechecker, it does not require explicit type annotations for function parameters or recursive function definitions. Instead, it generates fresh type variables and uses unification to determine the types of expressions.

Its main characteristics are:

- **Type inference**: types are automatically reconstructed without explicit annotations. 
- **Parametric polymorphism**: let-bound expressions can be generalized and instantiated at different types. 
- **Unification**: type constraints are solved by unifying compatible types. 
- **Occurs check**: prevents the construction of infinite types. 
- **Substitution composition**: accumulated type constraints are progressively combined to maintain consistent type information. 

Explicit type annotations are rejected to keep the inference algorithm independent of user-provided type declarations.

##### Inference Rules

The following rules illustrate how type inference and polymorphism are handled by the typechecker.

**Notation**:

- $\Gamma$ is the typing context, mapping identifiers to type schemes.
- $\tau$ denotes a type, while $S$ denotes a substitution.
- $\Gamma \vdash t : \tau, S$ means that expression $t$ has type $\tau$, producing substitution $S$.
- $\mathrm{unify}(\tau_1,\tau_2)$ computes a substitution that makes the two types equal, if one exists.
- $\mathrm{gener}(\Gamma,\tau)$ generalizes type $\tau$ with respect to context $\Gamma$, producing a type scheme.

Fresh variables are type variables that have not been used before.

Substitutions are applied from right to left: $S_2S_1$ means that $S_1$ is applied first, followed by $S_2$.

###### Arithmetic Expression

The Plus rule infers the types of both operands and uses unification to ensure that they are integers.

$$
\frac{
\begin{array}{c}
\Gamma \vdash t_1 : \tau_1, S_1
\
S_1\Gamma \vdash t_2 : \tau_2, S_2
\
S_3 = \mathrm{unify}(S_2\tau_1,\text{int})
\
S_4 = \mathrm{unify}(S_3\tau_2,\text{int})
\end{array}
}{
\Gamma \vdash t_1+t_2 : \text{int}, S_4S_3S_2S_1
}
$$

###### Conditional expressions

The ITE rule ensures that the condition has type bool and that both branches have compatible types.

$$
\frac{
\begin{array}{c}
\Gamma \vdash t_1 : \tau_1, S_1
\qquad
S_1\Gamma \vdash t_2 : \tau_2, S_2
\
S_2S_1\Gamma \vdash t_3 : \tau_3, S_3
\
S_4 = \mathrm{unify}(S_3S_2\tau_1,\text{bool})
\
S_5 = \mathrm{unify}(S_4S_3\tau_2,S_4\tau_3)
\end{array}
}{
\Gamma \vdash
\text{if }t_1\text{ then }t_2\text{ else }t_3
:
S_5S_4\tau_3,\ S_5S_4S_3S_2S_1
}
$$

###### Fun Expression

The Fun rule infers the type of a lambda abstraction. A fresh type variable is assigned to the function parameter, and the body is typechecked in an extended context containing this binding. The resulting function type is an arrow from the inferred parameter type to the inferred body type, with the substitution applied to the parameter type.

$$
\frac{
\tau\ \text{fresh}
\qquad
\Gamma[x \mapsto \tau] \vdash t : \tau', S
}{
\Gamma \vdash
\text{fun }x\text{ => }t
:
S\tau \to \tau',\ S
}
$$

###### Let Expression

The Let rule introduces let-polymorphism. After inferring the type of the bound expression, its type is generalized with respect to the updated context. The resulting type scheme can be instantiated independently at each occurrence of the variable.

$$
\frac{
\Gamma \vdash t_1 : \tau_1, S_1
\qquad
S_1\Gamma[x \mapsto \mathrm{gener}(S_1\Gamma,\tau_1)]
\vdash t_2 : \tau_2, S_2
}{
\Gamma \vdash
\text{let }x=t_1\text{ in }t_2
:
\tau_2,\ S_2S_1
}
$$

###### LetFun Expression

The LetFun rule handles recursive function definitions without requiring explicit type annotations. Fresh type variables are initially assigned to the function and its parameter. The inferred function type is then constrained through unification and generalized before checking the enclosing expression.

$$
\frac{
\begin{array}{c}
\tau' \text{ fresh}
\qquad
\tau'' \text{ fresh}
\
\Gamma[f\mapsto\tau'][x\mapsto\tau'']
\vdash t_1 : \tau_1,S_1
\
S_2 = \mathrm{unify}(S_1\tau',S_1\tau''\to\tau_1)
\
S_2S_1\Gamma[f\mapsto S_2S_1\tau']
\vdash t_2 : \tau_2,S_3
\end{array}
}{
\Gamma \vdash
\text{letfun }f\ x=t_1\text{ in }t_2
:
\tau_2,\ S_3S_2S_1
}
$$

##### Implementation Details

The implementation is based on the following components:

- **Typing context**: represented by `Scope<TypeSchema>`, it associates identifiers with type schemes, supporting both monomorphic and polymorphic bindings.
- **Fresh variable generation**: `FreshVarGen` generates unique type variables using a monotonically increasing counter.
- **Substitutions**: `Substitution` maintains mappings from type variables to types and supports recursive application and composition.
- **Unification**: resolves type constraints and performs an occurs check to prevent infinite types.
- **Generalization and instantiation**: let-bound expressions are generalized with respect to the typing context, while polymorphic type schemes are instantiated with fresh variables when accessed. 
- **Recursive functions**: function and parameter types are initially represented by fresh monomorphic variables. Once the function body has been checked, its inferred type is generalized before checking the enclosing expression.

Unlike the Basic Typechecker, the Hindley–Milner implementation rejects explicit type annotations, relying entirely on type inference.

# Testing

The project includes several levels of testing to verify the correctness of its components and the overall compiler behavior.

- **In-file tests**: Most source files contain unit tests defined alongside the code they test. These tests cover individual functions and components.
- **Integration tests**: Some modules provide additional tests in dedicated tests/ directories, allowing different components to be tested together.
- **Example programs**: The examples/ directories contain sample programs that can be executed to experiment with the languages and verify the behavior of the interpreters and compilers.

## Running tests

To run all unit and integration tests across the workspace, execute:

```bash
cargo test --workspace
```

To build and run the example programs, refer to the instructions provided in the corresponding compiler sections.