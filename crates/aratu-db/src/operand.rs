//! The values that a column is compared with. Each is fixed, or read again whenever the query runs.

pub(crate) mod list;

use std::fmt;
use std::rc::Rc;

use aratu::{Memo, Signal, untrack};
use aratu_db_core::{Count, Statement};
use aratu_db_engine::Value;

use crate::Field;
use crate::marker::{ByClosure, ByMemo, ByReference, BySignal, ByValue};

/// A parameter of a query: a fixed value, or a function that returns the current one.
#[derive(Clone)]
pub struct Operand(Source);

#[derive(Clone)]
enum Source {
    Fixed(Value),
    Read(Rc<dyn Fn() -> Value>),
}

impl Operand {
    pub(crate) fn fixed(value: Value) -> Self {
        Self(Source::Fixed(value))
    }

    pub(crate) fn read(read: impl Fn() -> Value + 'static) -> Self {
        Self(Source::Read(Rc::new(read)))
    }

    pub(crate) fn map(self, change: fn(Value) -> Value) -> Self {
        match self.0 {
            Source::Fixed(value) => Self::fixed(change(value)),
            Source::Read(read) => Self::read(move || change(read())),
        }
    }

    pub(crate) fn into_count(self) -> Count<Self> {
        match self.0 {
            Source::Fixed(Value::Integer(count)) => Count::Fixed(count),
            source => Count::Param(Self(source)),
        }
    }

    pub(crate) fn get(&self) -> Value {
        match &self.0 {
            Source::Fixed(value) => value.clone(),
            Source::Read(read) => read(),
        }
    }

    fn into_value(self) -> Value {
        match self.0 {
            Source::Fixed(value) => value,
            Source::Read(read) => read(),
        }
    }
}

impl fmt::Debug for Operand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Source::Fixed(value) => value.fmt(f),
            Source::Read(_) => f.write_str("a function"),
        }
    }
}

pub(crate) fn with_current_values(statement: Statement<Operand>) -> Statement<Value> {
    let Statement { sql, params } = statement;
    let params = untrack(|| params.into_iter().map(Operand::into_value).collect());
    Statement { sql, params }
}

/// A value to compare a column of type `V` with: the value, a reference to it, or a signal, memo or closure that returns
/// it. A live query follows the last three.
#[diagnostic::on_unimplemented(
    message = "a column of `{V}` cannot be compared with `{Self}`",
    label = "expected a `{V}`",
    note = "a signal, a memo or a closure that returns a `{V}` is accepted too",
    note = "for an `Option`, compare with its inner value, or use `is_null()` or `is_not_null()`"
)]
pub trait IntoOperand<V, Marker> {
    #[doc(hidden)]
    fn into_operand(self) -> Operand;
}

impl<V: Field> IntoOperand<V, ByValue> for V {
    fn into_operand(self) -> Operand {
        Operand::fixed(self.into_value())
    }
}

impl<V: Field> IntoOperand<V, ByReference> for &V {
    fn into_operand(self) -> Operand {
        Operand::fixed(self.clone().into_value())
    }
}

impl IntoOperand<String, ByReference> for &str {
    fn into_operand(self) -> Operand {
        Operand::fixed(self.into())
    }
}

impl<V: Field> IntoOperand<V, BySignal> for Signal<V> {
    fn into_operand(self) -> Operand {
        Operand::read(move || self.get().into_value())
    }
}

impl<V: Field + PartialEq> IntoOperand<V, ByMemo> for Memo<V> {
    fn into_operand(self) -> Operand {
        Operand::read(move || self.get().into_value())
    }
}

impl<V: Field, F: Fn() -> V + 'static> IntoOperand<V, ByClosure> for F {
    fn into_operand(self) -> Operand {
        Operand::read(move || self().into_value())
    }
}
