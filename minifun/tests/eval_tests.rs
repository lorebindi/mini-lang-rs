mod common;
use common::*;
use minifun::ast::*;
use minifun::eval::Value;

// -----------------------------------------------------------------------------
// Primitive values
// -----------------------------------------------------------------------------

#[test]
fn evaluates_integer_literals() {
    assert_num(eval_term(&num(42)), 42);
}

#[test]
fn evaluates_boolean_literals() {
    assert_bool(eval_term(&Term::True), true);
    assert_bool(eval_term(&Term::False), false);
}

// -----------------------------------------------------------------------------
// Variables and operators
// -----------------------------------------------------------------------------

#[test]
fn evaluates_variables() {
    let term = let_("x", num(42), var("x"));

    assert_num(eval_term(&term), 42);
}

#[test]
fn evaluates_arithmetic_operations() {
    assert_num(eval_term(&bin(BinOp::Add, num(10), num(5))), 15);
    assert_num(eval_term(&bin(BinOp::Sub, num(10), num(5))), 5);
    assert_num(eval_term(&bin(BinOp::Mul, num(10), num(5))), 50);
}

#[test]
fn evaluates_nested_arithmetic_operations() {
    // (10 + 5) * (8 - 3) = 75
    let term = bin(
        BinOp::Mul,
        bin(BinOp::Add, num(10), num(5)),
        bin(BinOp::Sub, num(8), num(3)),
    );

    assert_num(eval_term(&term), 75);
}

#[test]
fn evaluates_comparison() {
    assert_bool(eval_term(&bin(BinOp::Lt, num(3), num(5))), true);
    assert_bool(eval_term(&bin(BinOp::Lt, num(5), num(3))), false);
}

#[test]
fn evaluates_boolean_operations() {
    assert_bool(eval_term(&bin(BinOp::And, Term::True, Term::True)), true);
    assert_bool(eval_term(&bin(BinOp::And, Term::True, Term::False)), false);
}

#[test]
fn evaluates_logical_negation() {
    assert_bool(eval_term(&not_(Term::True)), false);
    assert_bool(eval_term(&not_(Term::False)), true);
}

// -----------------------------------------------------------------------------
// Conditional expressions
// -----------------------------------------------------------------------------

#[test]
fn evaluates_conditional_branches() {
    assert_num(eval_term(&iff(Term::True, num(1), num(2))), 1);
    assert_num(eval_term(&iff(Term::False, num(1), num(2))), 2);
}

#[test]
fn evaluates_nested_conditionals() {
    let term = iff(
        Term::True,
        iff(Term::False, num(1), num(2)),
        num(3),
    );

    assert_num(eval_term(&term), 2);
}

// Let bindings and scoping

#[test]
fn evaluates_let_binding() {
    let term = let_(
        "x",
        num(10),
        bin(BinOp::Add, var("x"), num(5)),
    );

    assert_num(eval_term(&term), 15);
}

#[test]
fn evaluates_nested_let_bindings() {
    let term = let_(
        "x",
        num(10),
        let_(
            "y",
            num(20),
            bin(BinOp::Add, var("x"), var("y")),
        ),
    );

    assert_num(eval_term(&term), 30);
}

#[test]
fn evaluates_variable_shadowing() {
    let term = let_(
        "x",
        num(10),
        let_("x", num(20), var("x")),
    );

    assert_num(eval_term(&term), 20);
}

// Functions and closures

#[test]
fn evaluates_lambda_abstraction() {
    let term = fun_unannotated("x", var("x"));

    assert!(matches!(eval_term(&term), Value::Closure(_)));
}

#[test]
fn evaluates_function_application() {
    // (fun x => x) 42 = 42
    let term = app(
        fun_unannotated("x", var("x")),
        num(42),
    );

    assert_num(eval_term(&term), 42);
}

#[test]
fn evaluates_function_application_with_computation() {
    // (fun x => x + 1) 41 = 42
    let term = app(
        fun_unannotated(
            "x",
            bin(BinOp::Add, var("x"), num(1)),
        ),
        num(41),
    );

    assert_num(eval_term(&term), 42);
}

#[test]
fn evaluates_higher_order_functions() {
    // (fun f => f 10) (fun x => x * 2) = 20
    let term = app(
        fun_unannotated("f", app(var("f"), num(10))),
        fun_unannotated(
            "x",
            bin(BinOp::Mul, var("x"), num(2)),
        ),
    );

    assert_num(eval_term(&term), 20);
}

#[test]
fn closures_preserve_lexical_environment() {
    // let x = 10 in
    // let f = fun y => x + y in
    // let x = 20 in
    // f 1
    //
    // Expected result: 11

    let term = let_(
        "x",
        num(10),
        let_(
            "f",
            fun_unannotated(
                "y",
                bin(BinOp::Add, var("x"), var("y")),
            ),
            let_(
                "x",
                num(20),
                app(var("f"), num(1)),
            ),
        ),
    );

    assert_num(eval_term(&term), 11);
}

// Recursive functions

#[test]
fn evaluates_recursive_function() {
    // letfun factorial n =
    //     if n < 1 then 1
    //     else n * factorial (n - 1)
    // in factorial 5
    //
    // Expected result: 120

    let factorial_body = iff(
        bin(BinOp::Lt, var("n"), num(1)),
        num(1),
        bin(
            BinOp::Mul,
            var("n"),
            app(
                var("factorial"),
                bin(BinOp::Sub, var("n"), num(1)),
            ),
        ),
    );

    let term = letfun_unannotated(
        "factorial",
        "n",
        factorial_body,
        app(var("factorial"), num(5)),
    );

    assert_num(eval_term(&term), 120);
}

#[test]
fn evaluates_recursive_function_with_zero_argument() {
    let factorial_body = iff(
        bin(BinOp::Lt, var("n"), num(1)),
        num(1),
        bin(
            BinOp::Mul,
            var("n"),
            app(
                var("factorial"),
                bin(BinOp::Sub, var("n"), num(1)),
            ),
        ),
    );

    let term = letfun_unannotated(
        "factorial",
        "n",
        factorial_body,
        app(var("factorial"), num(0)),
    );

    assert_num(eval_term(&term), 1);
}