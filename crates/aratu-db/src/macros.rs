//! What the code of the derive macros needs. It is not part of the API.

use std::fmt::Write;

pub use aratu_db_core::{
    ColumnKind, ColumnSchema, DefaultValue, IndexSchema, RelationSchema, TableSchema,
};
use aratu_db_engine::Value;
use serde::Serialize;

use crate::{Field, IntoValue, Table};

#[diagnostic::on_unimplemented(
    message = "a reference stores the primary key of the other table, which is a `{Key}`",
    label = "expected a `{Key}`"
)]
pub trait Holds<Key> {}

impl<Key> Holds<Key> for Key {}

pub const fn holds_the_key_of<Parent: Table, Kind: Field>()
where
    Kind::Base: Holds<Parent::Key>,
{
}

pub fn literal<Kind: Field, Marker>(default: impl IntoValue<Kind, Marker>) -> String {
    as_sql(&default.into_value())
}

pub fn text_of_variant(variant: &impl Serialize) -> Value {
    match serde_json::to_value(variant) {
        Ok(serde_json::Value::String(name)) => Value::Text(name),
        Ok(other) => Value::Text(other.to_string()),
        Err(_) => Value::Null,
    }
}

fn as_sql(value: &Value) -> String {
    match value {
        Value::Null => "NULL".to_owned(),
        Value::Integer(number) => number.to_string(),
        Value::Real(number) => format!("{number:?}"),
        Value::Text(text) => format!("'{}'", text.replace('\'', "''")),
        Value::Blob(bytes) => {
            let mut sql = String::from("x'");
            for byte in bytes {
                let _ = write!(sql, "{byte:02x}");
            }
            sql.push('\'');
            sql
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_written_as_sql_literals() {
        let cases: [(Value, &str); 6] = [
            (Value::Null, "NULL"),
            ((-3_i64).into(), "-3"),
            (1.0_f64.into(), "1.0"),
            (0.1_f64.into(), "0.1"),
            ("it's".into(), "'it''s'"),
            (vec![0_u8, 255].into(), "x'00ff'"),
        ];
        for (value, expected) in cases {
            assert_eq!(as_sql(&value), expected);
        }
    }
}
