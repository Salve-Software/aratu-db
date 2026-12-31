use std::fmt;
use std::marker::PhantomData;

use aratu_db_core::{Comparison, Condition as Node};
use aratu_db_engine::Value;

use crate::{Condition, Field, IntoList, IntoOperand, Listed, Operand, Order};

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

impl<T, V: Field> Column<T, V>
where
    V::Base: Listed,
{
    /// Finds the rows with one of these values. The list can have any length, and can come from a signal.
    pub fn in_array<Marker>(self, values: impl IntoList<V::Base, Marker>) -> Condition<T> {
        Condition::new(Node::IsIn(self.name, values.into_list()))
    }
}

impl<T, V: Field<Base = String>> Column<T, V> {
    /// Matches a pattern, in which `%` is any text and `_` any character. It ignores the case of ASCII letters.
    pub fn like<Marker>(self, pattern: impl IntoOperand<String, Marker>) -> Condition<T> {
        self.compare(Comparison::Like, pattern.into_operand())
    }

    /// Finds a text anywhere in the column, as for a search field. It ignores the case of ASCII letters. In a large table it is
    /// much faster with an index of the order and this column, as `[updated_at, title]`.
    pub fn contains<Marker>(self, text: impl IntoOperand<String, Marker>) -> Condition<T> {
        let text = text.into_operand().map(escape_wildcards);
        Condition::new(Node::Contains(self.name, text))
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

fn escape_wildcards(text: Value) -> Value {
    let Value::Text(text) = text else {
        return text;
    };
    let mut escaped = String::with_capacity(text.len());
    for letter in text.chars() {
        if matches!(letter, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(letter);
    }
    Value::Text(escaped)
}
