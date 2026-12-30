use std::fmt;
use std::marker::PhantomData;
use std::ops::Not;

use aratu_db_core::Condition as Node;

use crate::Operand;

/// A condition on the rows of the table `T`: `Task::is_done.eq(false).and(Task::title.contains(search))`. A `!` before it
/// finds the other rows.
#[must_use = "a condition does nothing until it is passed to `filter`"]
pub struct Condition<T> {
    pub(crate) node: Node<Operand>,
    marker: PhantomData<fn() -> T>,
}

impl<T> Condition<T> {
    pub(crate) fn new(node: Node<Operand>) -> Self {
        Self {
            node,
            marker: PhantomData,
        }
    }

    pub fn and(self, other: Self) -> Self {
        Self::new(self.node.and(other.node))
    }

    pub fn or(self, other: Self) -> Self {
        Self::new(self.node.or(other.node))
    }
}

impl<T> Clone for Condition<T> {
    fn clone(&self) -> Self {
        Self::new(self.node.clone())
    }
}

impl<T> fmt::Debug for Condition<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.node.fmt(f)
    }
}

impl<T> Not for Condition<T> {
    type Output = Self;

    fn not(self) -> Self {
        Self::new(Node::Not(Box::new(self.node)))
    }
}

/// Finds the rows that meet all conditions of a list. An empty list finds every row.
pub fn and<T>(conditions: impl IntoIterator<Item = Condition<T>>) -> Condition<T> {
    Condition::new(Node::All(nodes(conditions)))
}

/// Finds the rows that meet at least one condition of a list. An empty list finds no row.
pub fn or<T>(conditions: impl IntoIterator<Item = Condition<T>>) -> Condition<T> {
    Condition::new(Node::Any(nodes(conditions)))
}

fn nodes<T>(conditions: impl IntoIterator<Item = Condition<T>>) -> Vec<Node<Operand>> {
    let conditions = conditions.into_iter();
    conditions.map(|condition| condition.node).collect()
}
