//! Big-step (natural operational semantics) evaluator for the **MiniFun** language.
//!
//! Evaluates a 'Term' under an 'Environment' ('Scope<Value>') into a 'Value'
//! ('Num', 'Bool', or 'Closure'). Assumes the input has already passed typechecking:
//! unbound variables and ill-typed forms are treated as internal invariants via
//! 'expect' and 'unreachable!'.

use std::rc::Rc;

use crate::ast::*;
use crate::scope::Scope;

pub type Environment = Scope<Value>;

#[derive(Clone)]
pub struct Closure {
    pub rec_name: Option<String>,
    pub param: String,
    pub body: Term,
    pub env: Rc<Environment>,
}

#[derive(Clone)]
pub enum Value {
    Num(i32),
    Bool(bool),
    Closure(Closure),
}

fn apply_op(op: BinOp, v1: Value, v2: Value) -> Value {
    match (op, v1, v2) {
        (BinOp::Add, Value::Num(a), Value::Num(b)) => Value::Num(a.wrapping_add(b)),
        (BinOp::Sub, Value::Num(a), Value::Num(b)) => Value::Num(a.wrapping_sub(b)),
        (BinOp::Mul, Value::Num(a), Value::Num(b)) => Value::Num(a.wrapping_mul(b)),
        (BinOp::Lt, Value::Num(a), Value::Num(b)) => Value::Bool(a < b),
        (BinOp::And, Value::Bool(a), Value::Bool(b)) => Value::Bool(a && b),
        _ => unreachable!("ill-typed binary operation: typechecker bug"),
    }
}

pub fn eval(env: &Rc<Environment>, t: &Term) -> Value {
    match t {
        // Num, True, False
        Term::Num(n) => Value::Num(*n),
        Term::True => Value::Bool(true),
        Term::False => Value::Bool(false),

        Term::Var(x) => env
            .lookup(x)
            .cloned()
            .expect("unbound variable: typechecker bug"),

        Term::BinOp(op, t1, t2) => {
            let v1 = eval(env, t1);
            let v2 = eval(env, t2);
            apply_op(*op, v1, v2)
        }

        Term::Not(t) =>{
            match eval(env, t) {
                Value::Bool(b) => Value::Bool(!b),
                _ => unreachable!("`not` on non-bool: typechecker bug"),
            }
        }

        Term::If(cond, t1, t2) => {
            match eval(env, cond) {
                Value::Bool(true) => eval(env, t1),
                Value::Bool(false) => eval(env, t2),
                _ => unreachable!("non-bool condition: typechecker bug"),
            }
        }

        Term::Fun(param, _ty, body) => Value::Closure(Closure {
            rec_name: None,
            param: param.clone(),
            body: (**body).clone(),
            env: Rc::clone(env),
        }),

        Term::Let(x, t1, t2) => {
            let v1 = eval(env, t1);
            let new_env = Rc::new(env.extend(x.clone(), v1));
            eval(&new_env, t2)
        }

        Term::LetFun(f, x, _ty, t1, t2) => {
            let clo = Value::Closure(Closure {
                rec_name: Some(f.clone()),
                param: x.clone(),
                body: (**t1).clone(),
                env: Rc::clone(env),
            });
            let new_env = Rc::new(env.extend(f.clone(), clo));
            eval(&new_env, t2)
        }

        Term::App(t1, t2) => {
            let clo = match eval(env, t1) {
                Value::Closure(c) => c,
                _ => unreachable!("application of non-function: typechecker bug"),
            };
            let arg = eval(env, t2);

            let mut call_env = Rc::clone(&clo.env); // ρ'

            // RecFunApp: extend the environment with the function name in case of recursive function
            if let Some(f) = &clo.rec_name {
                call_env = Rc::new(call_env.extend(f.clone(), Value::Closure(clo.clone())));
            }

            // Extend the environment with the param value
            call_env = Rc::new(call_env.extend(clo.param.clone(), arg));

            eval(&call_env, &clo.body)
        }
    }
}