use std::collections::HashSet;
use crate::ast::{ArithExpr, BoolExpr, Cmd, Prog};

// ---------- AST builders ----------

pub fn num(n: i64) -> ArithExpr { ArithExpr::Num(n) }
pub fn var(x: &str) -> ArithExpr { ArithExpr::Var(x.to_string()) }
pub fn add(a: ArithExpr, b: ArithExpr) -> ArithExpr { ArithExpr::Add(Box::new(a), Box::new(b)) }
pub fn sub(a: ArithExpr, b: ArithExpr) -> ArithExpr { ArithExpr::Sub(Box::new(a), Box::new(b)) }
pub fn mul(a: ArithExpr, b: ArithExpr) -> ArithExpr { ArithExpr::Mul(Box::new(a), Box::new(b)) }
pub fn lt(a: ArithExpr, b: ArithExpr) -> BoolExpr { BoolExpr::Lt(Box::new(a), Box::new(b)) }
pub fn not(a: BoolExpr) -> BoolExpr { BoolExpr::Not(Box::new(a)) }
pub fn and(a: BoolExpr, b: BoolExpr) -> BoolExpr { BoolExpr::And(Box::new(a), Box::new(b)) }
pub fn assign(x: &str, e: ArithExpr) -> Cmd { Cmd::Assign(x.to_string(), e) }
pub fn seq(a: Cmd, b: Cmd) -> Cmd { Cmd::Seq(Box::new(a), Box::new(b)) }
pub fn if_(c: BoolExpr, a: Cmd, b: Cmd) -> Cmd { Cmd::If(c, Box::new(a), Box::new(b)) }
pub fn while_(c: BoolExpr, body: Cmd) -> Cmd { Cmd::While(c, Box::new(body)) }
pub fn bracket(cmd: Cmd) -> Cmd { Cmd::Bracket(Box::new(cmd)) }
pub fn prog(output: &str, body: Cmd) -> Prog {
    Prog { input: "in".to_string(), output: output.to_string(), body }
}

// ---------- Dataflow Analysis helpers ----------

pub fn set(vars: &[&str]) -> HashSet<String> {
    vars.iter().map(|v| v.to_string()).collect()
}