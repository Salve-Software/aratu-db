//! The values of columns and parameters.

mod deserialize;

use aratu::{Date, Moment, Time};
use rusqlite::ToSql;
use rusqlite::types::{Assign, ValueRef};

/// A value of a column or a parameter. A row whose columns are not known is a `Vec<Value>`.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    #[default]
    Null,
    Integer(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

macro_rules! from_integers {
    ($($kind:ty),*) => {
        $(impl From<$kind> for Value {
            fn from(number: $kind) -> Self {
                Self::Integer(number.into())
            }
        })*
    };
}

from_integers!(bool, i8, i16, i32, i64, u8, u16, u32);

macro_rules! from_large_integers {
    ($($kind:ty),*) => {
        $(impl From<$kind> for Value {
            fn from(number: $kind) -> Self {
                Self::Integer(i64::try_from(number).unwrap_or(i64::MAX))
            }
        })*
    };
}

from_large_integers!(u64, usize);

macro_rules! from_displayed {
    ($($kind:ty),*) => {
        $(impl From<$kind> for Value {
            fn from(value: $kind) -> Self {
                Self::Text(value.to_string())
            }
        })*
    };
}

from_displayed!(&String, Date, Time, Moment);

impl From<f32> for Value {
    fn from(number: f32) -> Self {
        Self::Real(number.into())
    }
}

impl From<f64> for Value {
    fn from(number: f64) -> Self {
        Self::Real(number)
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<Vec<u8>> for Value {
    fn from(bytes: Vec<u8>) -> Self {
        Self::Blob(bytes)
    }
}

impl<T: Into<Self>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Null, Into::into)
    }
}

impl ToSql for Value {
    fn to_sql(&self, place: Assign<'_>) -> rusqlite::Result<()> {
        let value = match self {
            Self::Null => ValueRef::Null,
            Self::Integer(number) => ValueRef::Integer(*number),
            Self::Real(number) => ValueRef::Real(*number),
            Self::Text(text) => ValueRef::Text(text.as_bytes()),
            Self::Blob(bytes) => ValueRef::Blob(bytes),
        };
        value.to_sql(place)
    }
}

/// The parameters of a statement, for `?1`, `?2` and so on: a tuple, an array, a `Vec`, or `()` for none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Params(pub(crate) Vec<Value>);

impl From<()> for Params {
    fn from((): ()) -> Self {
        Self::default()
    }
}

impl<T: Into<Value>, const N: usize> From<[T; N]> for Params {
    fn from(values: [T; N]) -> Self {
        Self(values.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<Value>> From<Vec<T>> for Params {
    fn from(values: Vec<T>) -> Self {
        Self(values.into_iter().map(Into::into).collect())
    }
}

macro_rules! from_tuples {
    ($($name:ident)+) => {
        impl<$($name: Into<Value>),+> From<($($name,)+)> for Params {
            #[expect(non_snake_case, reason = "each variable has the name of its type")]
            fn from(($($name,)+): ($($name,)+)) -> Self {
                Self(vec![$($name.into()),+])
            }
        }
    };
}

from_tuples!(A);
from_tuples!(A B);
from_tuples!(A B C);
from_tuples!(A B C D);
from_tuples!(A B C D E);
from_tuples!(A B C D E F);
from_tuples!(A B C D E F G);
from_tuples!(A B C D E F G H);
from_tuples!(A B C D E F G H I);
from_tuples!(A B C D E F G H I J);
from_tuples!(A B C D E F G H I J K);
from_tuples!(A B C D E F G H I J K L);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuples_arrays_and_lists_are_parameters() {
        let expected = Params(vec!["Milk".into(), true.into(), Value::Null]);
        assert_eq!(Params::from(("Milk", true, None::<i64>)), expected);
        assert_eq!(Params::from([1, 2]), Params::from(vec![1_i64, 2]));
        assert_eq!(Params::from(()), Params::default());
    }

    #[test]
    fn dates_are_stored_as_text() {
        let (day, time) = (Date::new(2026, 3, 9), Time::new(7, 30));
        let sent = Moment::from_unix_seconds(0);
        let expected = ["2026-03-09", "07:30", "1970-01-01T00:00:00.000Z"].map(Value::from);
        assert_eq!(Params::from((day, time, sent)).0, expected);
    }

    #[test]
    fn large_numbers_stop_at_the_largest_integer() {
        assert_eq!(Value::from(1_usize), Value::Integer(1));
        assert_eq!(Value::from(u64::MAX), Value::Integer(i64::MAX));
    }
}
