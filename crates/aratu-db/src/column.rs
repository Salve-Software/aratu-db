use std::fmt;
use std::marker::PhantomData;

use aratu_db_core::{Comparison, Condition as Node};

use crate::{Condition, Field, IntoOperand, Operand, Order};

/// A column of the table `T` that stores a `V`, such as `Task::title`.
pub struct Column<T, V> {
    pub(crate) name: &'static str,
    marker: PhantomData<fn() -> (T, V)>,
}

impl<T, V> Clone for Column<T, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, V> Copy for Column<T, V> {}

impl<T, V> fmt::Debug for Column<T, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

impl<T, V> Column<T, V> {
    #[doc(hidden)]
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            marker: PhantomData,
        }
    }

    /// Sorts from the smallest value to the largest. `NULL` comes first.
    pub fn asc(self) -> Order<T> {
        Order::new(self.name, false)
    }

    /// Sorts from the largest value to the smallest. `NULL` comes last.
    pub fn desc(self) -> Order<T> {
        Order::new(self.name, true)
    }

    fn compare(self, comparison: Comparison, operand: Operand) -> Condition<T> {
        Condition::new(Node::Compare(self.name, comparison, operand))
    }
}

impl<T, V: Field> Column<T, V> {
    pub fn eq<Marker>(self, value: impl IntoOperand<V::Base, Marker>) -> Condition<T> {
        self.compare(Comparison::Equal, value.into_operand())
    }

    /// Finds the rows with another value. As in SQL, a `NULL` is not one.
    pub fn ne<Marker>(self, value: impl IntoOperand<V::Base, Marker>) -> Condition<T> {
        self.compare(Comparison::NotEqual, value.into_operand())
    }

    pub fn gt<Marker>(self, value: impl IntoOperand<V::Base, Marker>) -> Condition<T> {
        self.compare(Comparison::Greater, value.into_operand())
    }

    pub fn gte<Marker>(self, value: impl IntoOperand<V::Base, Marker>) -> Condition<T> {
        self.compare(Comparison::GreaterOrEqual, value.into_operand())
    }

    pub fn lt<Marker>(self, value: impl IntoOperand<V::Base, Marker>) -> Condition<T> {
        self.compare(Comparison::Less, value.into_operand())
    }

    pub fn lte<Marker>(self, value: impl IntoOperand<V::Base, Marker>) -> Condition<T> {
        self.compare(Comparison::LessOrEqual, value.into_operand())
    }
}

impl<T, V: Field> Column<T, Option<V>> {
    pub fn is_null(self) -> Condition<T> {
        Condition::new(Node::IsNull(self.name))
    }

    pub fn is_not_null(self) -> Condition<T> {
        Condition::new(Node::IsNotNull(self.name))
    }
}
