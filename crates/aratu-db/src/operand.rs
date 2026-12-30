//! The values that a column is compared with.

pub(crate) mod list;

use aratu_db_core::{Count, Statement};
use aratu_db_engine::Value;

use crate::Field;
use crate::marker::{ByReference, ByValue};

/// A parameter of a query.
#[derive(Clone, Debug)]
pub struct Operand(Value);

impl Operand {
    pub(crate) fn fixed(value: Value) -> Self {
        Self(value)
    }

    pub(crate) fn map(self, change: fn(Value) -> Value) -> Self {
        Self(change(self.0))
    }

    pub(crate) fn into_count(self) -> Count<Self> {
        match self.0 {
            Value::Integer(count) => Count::Fixed(count),
            value => Count::Param(Self(value)),
        }
    }

    pub(crate) fn get(&self) -> Value {
        self.0.clone()
    }
}

pub(crate) fn with_current_values(statement: Statement<Operand>) -> Statement<Value> {
    let Statement { sql, params } = statement;
    let params = params.into_iter().map(|operand| operand.0).collect();
    Statement { sql, params }
}

/// A value to compare a column of type `V` with: the value or a reference to it.
#[diagnostic::on_unimplemented(
    message = "a column of `{V}` cannot be compared with `{Self}`",
    label = "expected a `{V}`",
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
