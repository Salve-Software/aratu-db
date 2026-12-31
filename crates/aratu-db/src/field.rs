use aratu::{Date, Moment, Time};
use aratu_db_core::ColumnKind;
use aratu_db_engine::Value;
use serde::de::DeserializeOwned;

/// A type that a column can store.
#[diagnostic::on_unimplemented(
    message = "a column cannot store a `{Self}`",
    label = "not a type for a column",
    note = "use a `String`, a number, a `bool`, a `Vec<u8>`, a `Moment`, a `Date`, a `Time`, or an `Option` of one of them",
    note = "an enum needs `#[derive(ColumnEnum, Serialize, Deserialize)]`"
)]
pub trait Field: DeserializeOwned + Clone + Send + 'static {
    /// The type without its `Option`, which is what a column is compared with.
    type Base: Field;
    #[doc(hidden)]
    const KIND: ColumnKind;
    #[doc(hidden)]
    const IS_NULLABLE: bool = false;
    #[doc(hidden)]
    const ZERO: Option<&'static str> = None;

    #[doc(hidden)]
    fn into_value(self) -> Value;
}

/// A type that a primary key can have.
#[diagnostic::on_unimplemented(
    message = "a primary key cannot be a `{Self}`",
    label = "not a type for a primary key",
    note = "use a `String` or an integer"
)]
pub trait Key: Field<Base = Self> {}

/// A type whose values `in_array` accepts.
pub trait Listed: Field {}

/// A type that can store when a row was written. An `i64` has milliseconds since 1970.
#[diagnostic::on_unimplemented(
    message = "an `updated_at` column cannot be a `{Self}`",
    label = "use a `Moment` or an `i64`"
)]
pub trait Clock: Field<Base = Self> {
    #[doc(hidden)]
    fn read(now: Moment) -> Value;
}

macro_rules! fields {
    ($($kind:ty => $column:ident, $zero:literal;)*) => {
        $(impl Field for $kind {
            type Base = Self;
            const KIND: ColumnKind = ColumnKind::$column;
            const ZERO: Option<&'static str> = Some($zero);

            fn into_value(self) -> Value {
                self.into()
            }
        })*
    };
}

fields! {
    String => Text, "''";
    i8 => Integer, "0";
    i16 => Integer, "0";
    i32 => Integer, "0";
    i64 => Integer, "0";
    u8 => Integer, "0";
    u16 => Integer, "0";
    u32 => Integer, "0";
    f32 => Real, "0";
    f64 => Real, "0";
    bool => Boolean, "0";
    Vec<u8> => Blob, "x''";
    Moment => DateTime, "'1970-01-01T00:00:00.000Z'";
    Date => Text, "'1970-01-01'";
    Time => Text, "'00:00'";
}

macro_rules! mark {
    ($mark:ident: $($kind:ty),*) => {
        $(impl $mark for $kind {})*
    };
}

mark!(Key: String, i8, i16, i32, i64, u8, u16, u32);
mark!(Listed: String, i8, i16, i32, i64, u8, u16, u32, f32, f64, bool, Moment, Date, Time);

impl<T: Field<Base = T>> Field for Option<T> {
    type Base = T;
    const KIND: ColumnKind = T::KIND;
    const IS_NULLABLE: bool = true;

    fn into_value(self) -> Value {
        self.map_or(Value::Null, T::into_value)
    }
}

impl Clock for Moment {
    fn read(now: Moment) -> Value {
        now.into_value()
    }
}

impl Clock for i64 {
    fn read(now: Moment) -> Value {
        now.unix_millis().into_value()
    }
}
