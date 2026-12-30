//! Hindley-Milner type inference engine (Algorithm W) for the 'minifun' language.
//!
//! This module implements constraint-based type reconstruction with support for:
//! - Unannotated function abstractions and parametric polymorphism via let-bound generalization.
//! - Fresh type variable generation and cumulative substitution composition.
//! - Rejection of explicit type annotations to enforce pure type inference.

use std::collections::HashSet;
use std::rc::Rc;
use crate::ast::*;
use crate::typing::{TypeVar, Typechecker};
use crate::scope::*;
use super::types::{Type, TypeSchema};
use super::errors::*;
use super::substitution::*;

pub type Context = Scope<TypeSchema>;

impl Context {
    /// Collects all free type variables present in the environment and its enclosing scopes.
    pub fn free_vars(&self) -> HashSet<TypeVar> {
        self.values().flat_map(|schema| schema.free_vars()).collect()
    }

    /// Returns a new context with the substitution applied to every binding,
    /// including those in the parent scopes. The original is left unchanged.
    pub fn apply(&self, subst: &Substitution) -> Self {
        self.map(|schema| subst.apply_to_schema(schema))
    }
}

/// Unifies two types, reporting a mismatch as the given, more specific error.
fn unify_or(t1: &Type, t2: &Type, on_mismatch: TypeError) -> Result<Substitution, TypecheckError> {
    t1.unify(t2).map_err(|err| match err {
        UnifyError::Mismatch { .. } => on_mismatch.into(),
        other => other.into(),
    })
}

/// Hindley-Milner type checker
pub struct HmTypeChecker {
    fresh_gen: FreshVarGen,
}

impl Typechecker for HmTypeChecker {
    fn typecheck(&mut self, term: &Term) -> Result<Type, TypecheckError> {
        // build a free context
        let initial_context = Context::new();
        // compute the inference
        let (raw_type, subst) = self.typecheck_term(term, &initial_context)?;
        // resolve
        Ok(subst.apply_to_type(&raw_type))
    }
}

impl HmTypeChecker {
    pub fn new() -> Self {
        Self { fresh_gen: FreshVarGen::new() }
    }

    pub fn typecheck_term(&mut self, input: &Term, context: &Context) -> Result<(Type,Substitution), TypecheckError> {
        match input {
            // Base literals
            Term::Num(_) => Ok((Type::Int, Substitution::new())),
            Term::True | Term::False => Ok((Type::Bool,Substitution::new())),
            // Variable lookup
            Term::Var(name) => self.var_typecheck(name, context),
            // Operators
            Term::Not(val) => self.not_typecheck(val, context),
            Term::BinOp(op, a, b) => self.binop_typecheck(*op, a, b, context),
            // Control flow
            Term::If(cond, t1, t2) => self.if_typecheck(cond, t1, t2, context),
            // Bindings and functions
            Term::Let(var, expr, in_term) => self.let_typecheck(var, expr, in_term, context),
            Term::Fun(param, None, body) => self.fun_typecheck(param, body, context),
            Term::Fun(param, Some(t), _body) =>
                Err(TypecheckError::Annotation(AnnotationError::Unexpected {target: param.clone(), ty: t.clone(), })),
            Term::App(function, argument) => self.app_typecheck(function, argument, context),
            Term::LetFun(fun_name, param, None, body, in_term) => self.letfun_typecheck(fun_name, param, body, in_term, context),
            Term::LetFun(fun_name, _param, Some(t), _body, _in_term) =>
                Err(TypecheckError::Annotation(AnnotationError::Unexpected {target: fun_name.clone(), ty: t.clone(),})),
        }
    }

    /// Typechecks a variable access ('name') by looking up its type in the current
    /// typing context, returning 'TypeError::UndefinedVariable' if not found.
    fn var_typecheck(&mut self, name: &str, context: &Context) -> Result<(Type,Substitution), TypecheckError> {
        match context.lookup(name) {
            Some(type_schema) => Ok((type_schema.inst(&mut self.fresh_gen), Substitution::new())),
            None => Err(TypecheckError::Type(TypeError::UndefinedVariable(name.to_owned())))
        }
    }

    /// Typechecks a logical NOT expression ('not val') by verifying that
    /// the operand evaluates to a boolean and returning 'Type::Bool'.
    fn not_typecheck (&mut self, val: &Term, context: &Context) -> Result<(Type,Substitution), TypecheckError> {
        let (typ,s1) = self.typecheck_term(val, context)?;

        // Apply the current substitution before unification (to resolve any variables that are already constrained)

        match typ.unify(&Type::Bool) {
            Ok(s2) => {
                let s = s2.compose(&s1);
                Ok((Type::Bool, s))
            },
            Err(_) => Err(TypecheckError::Type(TypeError::InvalidNotOperand {actual: typ, }))
        }
    }

    /// Typechecks a binary operation ('first op second') by checking both operands
    /// and verifying their types against the expected operand and result types for 'op'.
    fn binop_typecheck(&mut self, op: BinOp, first: &Term, second: &Term, context: &Context) -> Result<(Type,Substitution), TypecheckError> {

        // Determines the expected type of the operands and the return type based on the operator
        let (expected_operand_ty, result_ty) = match op {
            BinOp::Add | BinOp::Sub | BinOp::Mul => (Type::Int, Type::Int),
            BinOp::Lt => (Type::Int, Type::Bool),
            BinOp::And => (Type::Bool, Type::Bool),
        };

        // Recursive typecheck on the first operand
        let (typ1, s1) = self.typecheck_term(first, context)?;
        let ctx2 = context.apply(&s1);
        // Recursive typecheck on the second operand in the extended context
        let (typ2, s2) = self.typecheck_term(second, &ctx2)?;

        // Unify
        let left = s2.apply_to_type(&typ1);
        let s3 = unify_or(&left, &expected_operand_ty, TypeError::BinOpTypeMismatch {
            op,
            position: OperandPosition::Left,
            expected: expected_operand_ty.clone(),
            actual: left.clone(),
        })?;

        let right = s3.apply_to_type(&typ2);
        let s4 = unify_or(&right, &expected_operand_ty, TypeError::BinOpTypeMismatch {
            op,
            position: OperandPosition::Right,
            expected: expected_operand_ty.clone(),
            actual: right.clone(),
        })?;

        let subst = s4.compose(&s3).compose(&s2).compose(&s1);
        Ok((result_ty, subst))
    }

    /// Typechecks a conditional expression ('if cond then then_term else else_term')
    /// by ensuring 'cond' is a boolean and both branches evaluate to identical types.
    fn if_typecheck (&mut self, cond: &Term, then: &Term, else_t: &Term, context: &Context) -> Result<(Type,Substitution), TypecheckError> {
        // Typecheck the condition.
        let (tau1, s1) = self.typecheck_term(cond, context)?;
        let ctx1 = context.apply(&s1);

        // Typecheck the then-branch under the updated context.
        let (tau2, s2) = self.typecheck_term(then, &ctx1)?;
        let ctx2 = ctx1.apply(&s2);

        // Typecheck the else-branch under the updated context.
        let (tau3, s3) = self.typecheck_term(else_t, &ctx2)?;

        // Unify the condition type with bool.
        let cond_ty = s3.compose(&s2).apply_to_type(&tau1);
        let s4 = unify_or(&cond_ty, &Type::Bool, TypeError::IfConditionMismatch {
            actual: cond_ty.clone(),
        })?;
        // Unify the types of the two branches.
        let then_ty = s4.compose(&s3).apply_to_type(&tau2);
        let else_ty = s4.apply_to_type(&tau3);
        let s5 = unify_or(&then_ty, &else_ty, TypeError::BranchMismatch {
            then_type: then_ty.clone(),
            else_type: else_ty.clone(),
        })?;

        // Compute the resulting type and the accumulated substitution.
        let result_ty = s5.compose(&s4).apply_to_type(&tau3);
        let subst = s5.compose(&s4).compose(&s3).compose(&s2).compose(&s1);
        Ok((result_ty, subst))
    }

    /// Typechecks a function abstraction ('fun param => body') by checking
    /// 'body' in a context extended with the parameter and returning an arrow type.
    pub fn fun_typecheck (&mut self, param: &str, body:&Term, context: &Context) -> Result<(Type,Substitution), TypecheckError> {
        // Generate a fresh type variable for the parameter.
        let tau = Type::Var(self.fresh_gen.fresh());

        // Extend the context with a monomorphic binding for the parameter.
        let extended_context = context.extend(param.to_owned(), TypeSchema::new_monomorphic(tau.clone()));

        // Typecheck the function body in the extended context.
        let (tau1, s) = self.typecheck_term(body, &extended_context)?;
        // Construct the function type by applying the substitution to the parameter type.
        Ok ((Type::Arrow( Box::new(s.apply_to_type(&tau)), Box::new(tau1)), s))
    }

    /// Typechecks a variable binding ('let x = expr in in_term') by inferring the
    /// type of 'expr' and checking 'in_term' within the extended context.
    fn let_typecheck(&mut self, var_name: &str, expr: &Term, in_term: &Term, context: &Context) -> Result<(Type,Substitution), TypecheckError> {
        // Typecheck the bound expression.
        let (tau1, s1) = self.typecheck_term(expr, context)?;
        // Apply the substitution to the context.
        let ctx1 = context.apply(&s1);
        // Generalize the inferred type with respect to the free variables of the updated context.
        let schema = tau1.generalize(&ctx1.free_vars());
        // Extend the context with the generalized type scheme.
        let ctx2 = ctx1.extend(var_name.to_owned(), schema);
        // Typecheck the body in the extended context.
        let (tau2, s2) = self.typecheck_term(in_term, &ctx2)?;
        // Return the body's type and compose the accumulated substitutions.
        Ok((tau2,s2.compose(&s1)))
    }

    /// Typechecks a function application ('function argument') by verifying that
    /// 'function' evaluates to an arrow type and that 'argument' matches its expected parameter type.
    fn app_typecheck(&mut self, function: &Term, argument: &Term, context: &Context) -> Result<(Type,Substitution), TypecheckError> {
        // Typecheck the function expression.
        let (tau1, s1) = self.typecheck_term(function, context)?;
        let ctx1 = context.apply(&s1);
        // Typecheck the argument under the updated context.
        let (tau2, s2) = self.typecheck_term(argument, &ctx1)?;

        // Generate a fresh type variable for the application result.
        let tau3 = Type::Var(self.fresh_gen.fresh());
        let fun_ty = s2.apply_to_type(&tau1);

        if matches!(fun_ty, Type::Int | Type::Bool) {
            return Err(TypeError::NotAFunction { actual: fun_ty }.into());
        }

        // A mismatch is only possible when 'fun_ty' is already an arrow
        let expected = match &fun_ty {
            Type::Arrow(param, _) => (**param).clone(),
            _ => tau2.clone(),
        };

        // Unify the function type with an arrow from the argument type to the result type.
        let arrow = Type::Arrow(Box::new(tau2.clone()), Box::new(tau3.clone()));
        let s3 = unify_or(&fun_ty, &arrow, TypeError::ArgTypeMismatch {
            expected,
            actual: tau2,
        })?;

        // Return the resulting type and the accumulated substitution.
        Ok((s3.apply_to_type(&tau3), s3.compose(&s2).compose(&s1)))
    }

    /// Typechecks a recursive function definition ('letfun f x = body in in_term'):
    /// 'body' is checked with both 'f' and 'x' in scope, then 'in_term' is checked
    /// with 'f' bound to the inferred function type.
    fn letfun_typecheck(&mut self, fun_name: &str, param: &str, body: &Term, in_term: &Term, context: &Context) -> Result<(Type,Substitution), TypecheckError> {

        // The types of the function and of its parameter are still unknown,
        // so give each of them a fresh type variable
        let tau_f = Type::Var(self.fresh_gen.fresh());
        let tau_x = Type::Var(self.fresh_gen.fresh());

        // Typecheck the body with both the function (for recursive calls)
        // and its parameter in scope
        let ctx1 = context.extend(fun_name.to_owned(), TypeSchema::new_monomorphic(tau_f.clone()))
            .extend(param.to_owned(), TypeSchema::new_monomorphic(tau_x.clone()));
        let (tau1,s1) = self.typecheck_term(body, &ctx1)?;

        // The type assumed for the function must match what we found:
        // a function from the parameter type to the body type
        let arrow = Type::Arrow(Box::new(s1.apply_to_type(&tau_x)), Box::new(tau1));
        let s2 = s1.apply_to_type(&tau_f).unify(&arrow)?;

        // Typecheck 'in_term' starting from the original context, so that the
        // parameter is not visible. The function is bound without generalization.
        let s21 = &s2.compose(&s1);
        let ctx2 = context.apply(s21).extend(
            fun_name.to_owned(),
            TypeSchema::new_monomorphic(s21.apply_to_type(&tau_f))
        );

        let (tau2, s3) = self.typecheck_term(in_term, &ctx2)?;

        Ok((tau2, s3.compose(&s2).compose(&s1)))
    }
}
