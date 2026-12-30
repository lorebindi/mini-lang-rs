//! Big-step operational semantics interpreter and expression evaluator for 'miniimp'.
//!
//! This module implements direct execution over the Abstract Syntax Tree by maintaining
//! an evaluation 'Environment':
//! - 'eval_arith': Evaluates arithmetic expressions ('ArithExpr') to 64-bit signed integers ('i64'),
//!   resolving bound identifiers through the environment.
//! - 'eval_bool': Evaluates boolean expressions and comparisons ('BoolExpr') to 'bool'.
//! - 'eval_stmt': Executes commands ('Cmd') by mutating program state, handling sequential
//!   composition, conditionals, and standard 'while' loops.

use crate::ast::*;
use crate::enviroment::*;

pub fn eval_arith(expr: &ArithExpr, env: &Environment) -> i64 {
    match expr {
        ArithExpr::Num(n) => *n,
        ArithExpr::Var(x) => env.lookup(x),
        ArithExpr::Add(e1, e2) => eval_arith(e1, env) + eval_arith(e2, env),
        ArithExpr::Sub(e1, e2) => eval_arith(e1, env) - eval_arith(e2, env),
        ArithExpr::Mul(e1, e2) => eval_arith(e1, env) * eval_arith(e2, env),
    }
}

pub fn eval_bool(expr: &BoolExpr, env: &Environment) -> bool {
    match expr {
        BoolExpr::True => true,
        BoolExpr::False => false,
        BoolExpr::And(e1, e2) => {eval_bool(e1, env) && eval_bool(e2, env)},
        BoolExpr::Lt(e1, e2) => {eval_arith(e1, env) < eval_arith(e2, env)},
        BoolExpr::Not(e) => !eval_bool(e, env)
    }
}

pub fn eval_stmt(stmt: &Cmd, env: &mut Environment)  {
    match stmt {
        Cmd::Skip => (),
        Cmd::Assign(var, value) => env.update(var.to_string(), eval_arith(value, env)),
        Cmd::Seq(c1, c2) => {
            eval_stmt(c1, env);
            eval_stmt(c2, env);
        },
        Cmd::If(cond, c1, c2 ) => {
            if eval_bool(cond, env) {
                eval_stmt(c1, env);
            } else {
                eval_stmt(c2, env);
            }
        }
        Cmd::While(cond, c) => {
            while eval_bool(cond, env) {
                eval_stmt(c, env);
            }
        }
        Cmd::Bracket(c) => eval_stmt(c, env),
    }
}



#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{ArithExpr, BoolExpr, Cmd};
    use crate::test_utils::*;

    // ---------- Arithmetic evaluation ----------

    #[test]
    fn eval_arith_numbers_and_variables() {
        let mut env = Environment::new();
        env.update("x".to_string(), 10);

        assert_eq!(eval_arith(&num(42), &env), 42);
        assert_eq!(eval_arith(&var("x"), &env), 10);
    }

    #[test]
    fn eval_arith_addition() {
        let env = Environment::new();
        assert_eq!(eval_arith(&add(num(3), num(4)), &env), 7);
    }

    #[test]
    fn eval_arith_subtraction() {
        let env = Environment::new();
        assert_eq!(eval_arith(&sub(num(9), num(4)), &env), 5);
    }

    #[test]
    fn eval_arith_multiplication() {
        let env = Environment::new();
        assert_eq!(eval_arith(&mul(num(3), num(4)), &env), 12);
    }

    #[test]
    fn eval_arith_nested_expressions() {
        let env = Environment::new();

        // (x + 2) * (y - 1), with x = 3 and y = 5.
        let mut env = Environment::new();
        env.update("x".to_string(), 3);
        env.update("y".to_string(), 5);

        let expr = mul(
            add(var("x"), num(2)),
            sub(var("y"), num(1)),
        );

        assert_eq!(eval_arith(&expr, &env), 20);
    }

    // ---------- Boolean evaluation ----------

    #[test]
    fn eval_bool_constants() {
        let env = Environment::new();

        assert!(eval_bool(&BoolExpr::True, &env));
        assert!(!eval_bool(&BoolExpr::False, &env));
    }

    #[test]
    fn eval_bool_not() {
        let env = Environment::new();

        assert!(!eval_bool(&not(BoolExpr::True), &env));
        assert!(eval_bool(&not(BoolExpr::False), &env));
    }

    #[test]
    fn eval_bool_and() {
        let env = Environment::new();

        assert!(eval_bool(&and(BoolExpr::True, BoolExpr::True), &env));
        assert!(!eval_bool(&and(BoolExpr::True, BoolExpr::False), &env));
        assert!(!eval_bool(&and(BoolExpr::False, BoolExpr::True), &env));
        assert!(!eval_bool(&and(BoolExpr::False, BoolExpr::False), &env));
    }

    #[test]
    fn eval_bool_less_than() {
        let env = Environment::new();

        assert!(eval_bool(&lt(num(2), num(5)), &env));
        assert!(!eval_bool(&lt(num(5), num(2)), &env));
        assert!(!eval_bool(&lt(num(3), num(3)), &env));
    }

    #[test]
    fn eval_bool_nested_expression() {
        let env = Environment::new();

        // not (2 < 5 and 3 < 1)
        let expr = not(and(
            lt(num(2), num(5)),
            lt(num(3), num(1)),
        ));

        assert!(eval_bool(&expr, &env));
    }

    // ---------- Command evaluation ----------

    #[test]
    fn eval_skip_does_not_change_environment() {
        let mut env = Environment::new();
        env.update("x".to_string(), 10);

        eval_stmt(&Cmd::Skip, &mut env);

        assert_eq!(env.lookup("x"), 10);
    }

    #[test]
    fn eval_assignment() {
        let mut env = Environment::new();

        // x = 42
        eval_stmt(&assign("x", num(42)), &mut env);

        assert_eq!(env.lookup("x"), 42);
    }

    #[test]
    fn eval_assignment_using_existing_variable() {
        let mut env = Environment::new();
        env.update("x".to_string(), 10);

        // y = x + 5
        eval_stmt(&assign("y", add(var("x"), num(5))), &mut env);

        assert_eq!(env.lookup("y"), 15);
        assert_eq!(env.lookup("x"), 10);
    }

    #[test]
    fn eval_sequence() {
        let mut env = Environment::new();

        // x = 10; y = x + 5
        let cmd = seq(
            assign("x", num(10)),
            assign("y", add(var("x"), num(5))),
        );

        eval_stmt(&cmd, &mut env);

        assert_eq!(env.lookup("x"), 10);
        assert_eq!(env.lookup("y"), 15);
    }

    #[test]
    fn eval_if_then_branch() {
        let mut env = Environment::new();

        // if (2 < 5) then out=1 else out=0
        let cmd = if_(
            lt(num(2), num(5)),
            assign("out", num(1)),
            assign("out", num(0)),
        );

        eval_stmt(&cmd, &mut env);

        assert_eq!(env.lookup("out"), 1);
    }

    #[test]
    fn eval_if_else_branch() {
        let mut env = Environment::new();

        // if (5 < 2) then out=1 else out=0
        let cmd = if_(
            lt(num(5), num(2)),
            assign("out", num(1)),
            assign("out", num(0)),
        );

        eval_stmt(&cmd, &mut env);

        assert_eq!(env.lookup("out"), 0);
    }

    #[test]
    fn eval_while() {
        let mut env = Environment::new();
        env.update("n".to_string(), 5);

        // while (0 < n) then out=out+n; n= n-1
        let cmd = while_(
            lt(num(0), var("n")),
            seq(
                assign("out", add(var("out"), var("n"))),
                assign("n", sub(var("n"), num(1))),
            ),
        );

        env.update("out".to_string(), 0);

        eval_stmt(&cmd, &mut env);

        // 5 + 4 + 3 + 2 + 1 = 15.
        assert_eq!(env.lookup("out"), 15);
        assert_eq!(env.lookup("n"), 0);
    }

    #[test]
    fn eval_while_false_does_not_execute_body() {
        let mut env = Environment::new();
        env.update("x".to_string(), 10);

        let cmd = while_(
            BoolExpr::False,
            assign("x", num(0)),
        );

        eval_stmt(&cmd, &mut env);

        assert_eq!(env.lookup("x"), 10);
    }

    #[test]
    fn eval_bracket() {
        let mut env = Environment::new();

        let cmd = bracket(assign("x", num(42)));

        eval_stmt(&cmd, &mut env);

        assert_eq!(env.lookup("x"), 42);
    }

    // ---------- Complete programs ----------

    #[test]
    fn eval_factorial_program() {
        let mut env = Environment::new();
        env.update("n".to_string(), 5);

        let cmd = seq(
            assign("out", num(1)),
            while_(
                lt(num(0), var("n")),
                seq(
                    assign("out", mul(var("out"), var("n"))),
                    assign("n", sub(var("n"), num(1))),
                ),
            ),
        );

        eval_stmt(&cmd, &mut env);

        assert_eq!(env.lookup("out"), 120);
        assert_eq!(env.lookup("n"), 0);
    }
}