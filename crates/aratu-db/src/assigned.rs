//! The values that `set` and `#[column(default = …)]` accept.

use aratu_db_engine::Value;

use crate::Field;
use crate::marker::{ByInnerValue, ByReference, ByValue};

/// A value for a column of type `V`. An `Option` also accepts its inner value.
#[diagnostic::on_unimplemented(
    message = "a column of `{V}` cannot be set to `{Self}`",
    label = "expected a `{V}`",
    note = "for a signal, read it first: `set(Task::title, title.get())`"
)]
pub trait IntoValue<V, Marker> {
    #[doc(hidden)]
    fn into_value(self) -> Value;
}

impl<V: Field> IntoValue<V, ByValue> for V {
    fn into_value(self) -> Value {
        Field::into_value(self)
    }
}

impl<V: Field<Base = V>> IntoValue<Option<V>, ByInnerValue> for V {
    fn into_value(self) -> Value {
        Field::into_value(self)
    }
}

impl IntoValue<String, ByReference> for &str {
    fn into_value(self) -> Value {
        self.into()
    }
}

impl IntoValue<Option<String>, ByReference> for &str {
    fn into_value(self) -> Value {
        self.into()
    }
}
