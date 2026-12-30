//! This module defines a generic, immutable and persistent scope,
//! implemented as a singly linked list of variable bindings.
//!
//! Each scope extension creates a new head node while sharing the
//! existing list through reference counting ('Rc'). This allows
//! multiple scopes to share common bindings without copying them.
//!
//! The 'Scope<T>' abstraction is used in both the static and dynamic
//! semantics of MiniFun:
//! - 'Context': maps variable names to types or type schemas during typechecking.
//! - 'Environment': maps variable names to runtime values during evaluation.

use std::rc::Rc;

/// An immutable, persistent scope implemented as a single linked list
/// of variable bindings.
///
/// New bindings are added at the head, while existing nodes are shared
/// through reference counting ('Rc').
///
/// Cloning a scope is an O(1) operation..
pub struct Scope<T> {
    head: Option<Rc<Node<T>>>,
}

/// Represents a single variable binding in the scope.
///
/// Nodes are immutable and linked to the next binding, allowing multiple
/// scopes to share common list tails.
struct Node<T> {
    name: String,
    value: T,
    next: Option<Rc<Node<T>>>,
}

/// Implements shallow cloning by sharing the underlying linked list.
///
/// Only the reference to the head node is cloned, so the operation is O(1)
/// and does not require `T` to implement `Clone`.
impl<T> Clone for Scope<T> {
    fn clone(&self) -> Self {
        Self { head: self.head.clone() }
    }
}

impl<T> Scope<T> {
    /// Creates a new, empty scope.
    pub fn new() -> Self {
        Self { head: None }
    }

    /// Looks up a variable by name, starting from the most recent binding.
    ///
    /// Returns a reference to the associated value if the variable is found,
    /// or 'None' if no matching binding exists.
    ///
    /// Searching from the head naturally implements variable shadowing:
    /// the most recently introduced binding takes precedence.
    pub fn lookup(&self, var: &str) -> Option<&T> {
        let mut current = self.head.as_deref();
        while let Some(node) = current {
            if node.name == var {
                return Some(&node.value);
            }
            current = node.next.as_deref();
        }
        None
    }

    /// Creates a new scope by adding a binding at the head of the list.
    ///
    /// The current scope remains unchanged, and its existing list is shared
    /// through 'Rc'. The new scope therefore extends the previous one
    /// without copying its existing bindings.
    pub fn extend(&self, var: String, value: T) -> Self {
        Self {
            head: Some(Rc::new(Node {
                name: var,
                value,
                next: self.head.clone(),
            })),
        }
    }

    /// Returns an iterator over the nodes, from the most recent binding
    /// to the oldest.
    fn nodes(&self) -> impl Iterator<Item = &Node<T>> {
        std::iter::successors(self.head.as_deref(), |n| n.next.as_deref())
    }

    /// Returns an iterator over all values, from the most recent binding
    /// to the oldest.
    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.nodes().map(|n| &n.value)
    }

    /// Creates a new scope by applying the closure 'f' to every value in the current scope.
    ///
    /// The original scope remains unchanged. Variable names and their order
    /// are preserved, while new nodes are allocated with the transformed
    /// values.
    pub fn map(&self, mut f: impl FnMut(&T) -> T) -> Self {
        let nodes: Vec<&Node<T>> = self.nodes().collect();
        let head = nodes.into_iter().rev().fold(None, |next, n| {
            Some(Rc::new(Node {
                name: n.name.clone(),
                value: f(&n.value),
                next,
            }))
        });
        Self { head }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Scope<i32> {
        Scope::new()
            .extend("x".to_string(), 1)
            .extend("y".to_string(), 2)
    }

    #[test]
    fn lookup_finds_existing_bindings_only() {
        let s = sample();
        assert_eq!(s.lookup("x"), Some(&1));
        assert_eq!(s.lookup("y"), Some(&2));
        assert_eq!(s.lookup("z"), None);
        assert_eq!(Scope::<i32>::new().lookup("x"), None);
    }

    #[test]
    fn extend_shadows_without_changing_the_original() {
        let outer = sample();
        let inner = outer.extend("x".to_string(), 10);
        assert_eq!(inner.lookup("x"), Some(&10));
        assert_eq!(outer.lookup("x"), Some(&1));
    }

    #[test]
    fn extensions_share_the_tail() {
        let base = sample();
        let a = base.extend("a".to_string(), 3);
        let b = base.extend("b".to_string(), 4);

        let tail_a = a.head.as_ref().unwrap().next.as_ref().unwrap();
        let tail_b = b.head.as_ref().unwrap().next.as_ref().unwrap();
        assert!(Rc::ptr_eq(tail_a, tail_b));
        assert_eq!(a.lookup("b"), None);
    }

    #[test]
    fn map_preserves_order_and_shadowing() {
        let original = sample().extend("x".to_string(), 3);
        let mapped = original.map(|v| v * 10);

        assert_eq!(mapped.values().copied().collect::<Vec<_>>(), vec![30, 20, 10]);
        assert_eq!(mapped.lookup("x"), Some(&30));
        assert_eq!(original.lookup("x"), Some(&3));
    }
}