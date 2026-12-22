# mini-lang-rs
A Rust implementation of two small programming languages, **MiniImp** and **MiniFun**, developed to explore fundamental concepts of programming languages, including parsing, evaluation, operational semantics, type systems and type inference.

The project is organized as a Cargo workspace containing two independent crates, one for each language.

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

### MiniImp Operational Semantics

MiniImp uses a big-step operational semantics to describe how expressions are evaluated and how commands transform the program state.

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

A CFG with minimal blocks can be transformed into one with maximal blocks, by merging consecutive blocks.

Two blocks can be merged when the target block:
- Is not the entry block.
- Has exactly one predecessor.
- Has a predecessor that is not the entry block and has exactly one successor.

The statements of the merged blocks are concatenated in the same `Vec<BasicStmt>`. This process continues until no further merge is possible.

As a result, each block contains a maximal sequence of statements that can be executed consecutively without branching.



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

### MiniFun Operational Semantics

MiniFun uses a big-step operational semantics to describe the evaluation of expressions.

The evaluation judgment

$$ \rho \vdash t \longrightarrow t' $$

means that term $t$, evaluated in environment $\rho$, produces value $t'$.

The environment maps identifiers to values. The notation $\rho[x \mapsto v]$ denotes the environment obtained by associating value $v$ with variable $x$.

#### Arithmetich and Boolean Expression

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
- $\operatorname{unify}(\tau_1,\tau_2)$ computes a substitution that makes the two types equal, if one exists.
- $\operatorname{gener}(\Gamma,\tau)$ generalizes type $\tau$ with respect to context $\Gamma$, producing a type scheme.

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
S_3 = \operatorname{unify}(S_2\tau_1,\text{int})
\
S_4 = \operatorname{unify}(S_3\tau_2,\text{int})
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
S_4 = \operatorname{unify}(S_3S_2\tau_1,\text{bool})
\
S_5 = \operatorname{unify}(S_4S_3\tau_2,S_4\tau_3)
\end{array}
}{
\Gamma \vdash
\text{if }t_1\text{ then }t_2\text{ else }t_3
:
S_5S_4\tau_3,\ S_5S_4S_3S_2S_1
}
$$

###### Let Expression

The Let rule introduces let-polymorphism. After inferring the type of the bound expression, its type is generalized with respect to the updated context. The resulting type scheme can be instantiated independently at each occurrence of the variable.

$$
\frac{
\Gamma \vdash t_1 : \tau_1, S_1
\qquad
S_1\Gamma[x \mapsto \operatorname{gener}(S_1\Gamma,\tau_1)]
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
S_2 = \operatorname{unify}(S_1\tau',S_1\tau''\to\tau_1)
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