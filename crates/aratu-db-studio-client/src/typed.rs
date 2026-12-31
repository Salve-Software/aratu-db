//! What somebody typed into the Studio, as the value of a column. A text in the place of a number would be written by SQLite, and
//! the app could not read the row any more.

use aratu::Moment;
use aratu_db_core::{ColumnKind, ColumnSchema, DELETED_AT, TableSchema};
use aratu_db_engine::{Error, Value};
use serde_json::Value as Json;

struct Kind {
    kind: ColumnKind,
    is_nullable: bool,
}

pub(crate) fn value_for(
    table: Option<&TableSchema>,
    column: &str,
    typed: Json,
) -> Result<Value, Error> {
    let kind = table.and_then(|table| kind_of(table, column));
    match (kind, typed) {
        (Some(kind), Json::String(text)) => kind.read(column, text),
        (_, typed) => Ok(as_it_is(typed)),
    }
}

fn kind_of(table: &TableSchema, name: &str) -> Option<Kind> {
    let mut columns = table.columns.iter();
    let known = columns.find(|column| column.name == name);
    let of_column = |column: &ColumnSchema| Kind {
        kind: column.kind,
        is_nullable: column.is_nullable,
    };
    let deleted_at = (name == DELETED_AT).then_some(Kind {
        kind: ColumnKind::DateTime,
        is_nullable: true,
    });
    known.map(of_column).or(deleted_at)
}

impl Kind {
    fn read(&self, column: &str, text: String) -> Result<Value, Error> {
        if text.is_empty() && self.is_nullable {
            return Ok(Value::Null);
        }
        let read = match self.kind {
            ColumnKind::Text => return Ok(text.into()),
            ColumnKind::Integer => text.parse().ok().map(Value::Integer),
            ColumnKind::Real => text.parse().ok().map(Value::Real),
            ColumnKind::Boolean => boolean(&text),
            ColumnKind::DateTime => text.parse::<Moment>().ok().map(Value::from),
            ColumnKind::Blob => None,
        };
        let expected = match self.kind {
            ColumnKind::Text | ColumnKind::Integer => "a whole number",
            ColumnKind::Real => "a number",
            ColumnKind::Boolean => "true or false",
            ColumnKind::DateTime => "a date as 2026-12-31T10:00:00.000Z",
            ColumnKind::Blob => "bytes, which cannot be written here",
        };
        read.ok_or_else(|| Error::Cancelled(format!("`{column}` takes {expected}")))
    }
}

fn boolean(text: &str) -> Option<Value> {
    match text {
        "true" | "1" => Some(Value::Integer(1)),
        "false" | "0" => Some(Value::Integer(0)),
        _ => None,
    }
}

pub(crate) fn as_it_is(typed: Json) -> Value {
    match typed {
        Json::Null => Value::Null,
        Json::Bool(is_true) => Value::Integer(is_true.into()),
        Json::Number(number) => number.as_i64().map_or_else(
            || Value::Real(number.as_f64().unwrap_or_default()),
            Value::Integer,
        ),
        Json::String(text) => Value::Text(text),
        nested => Value::Text(nested.to_string()),
    }
}
