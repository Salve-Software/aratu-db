//! The values of columns as JSON.

use std::borrow::Cow;

use aratu::Moment;
use aratu_db_core::{ColumnKind, ColumnSchema};
use aratu_db_engine::Value;
use serde_json::Value as Json;

use crate::base64;

/// How a server writes a date.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dates {
    /// Milliseconds since 1970, as `Date.now()` returns in JavaScript.
    #[default]
    Millis,
    /// `2026-12-31T10:00:00.000Z`
    Text,
}

impl Dates {
    pub(crate) fn write(self, moment: Moment) -> Json {
        match self {
            Self::Millis => moment.unix_millis().into(),
            Self::Text => moment.to_string().into(),
        }
    }

    pub(crate) fn read(written: &str) -> Option<Moment> {
        let millis = written.parse().ok().map(Moment::from_unix_millis);
        millis.or_else(|| written.parse().ok())
    }
}

pub(crate) fn to_json(value: &Value, kind: ColumnKind, dates: Dates) -> Json {
    match (kind, value) {
        (_, Value::Null) => Json::Null,
        (ColumnKind::Boolean, Value::Integer(number)) => (*number != 0).into(),
        (ColumnKind::DateTime, Value::Text(text)) => match text.parse() {
            Ok(moment) => dates.write(moment),
            Err(_) => text.as_str().into(),
        },
        (_, Value::Integer(number)) => (*number).into(),
        (_, Value::Real(number)) => (*number).into(),
        (_, Value::Text(text)) => text.as_str().into(),
        (_, Value::Blob(bytes)) => base64::encode(bytes).into(),
    }
}

#[derive(Debug)]
pub(crate) enum Found<'a> {
    Null,
    Boolean(bool),
    Integer(i64),
    Real(f64),
    Text(Cow<'a, str>),
    Nested(Json),
}

impl Found<'_> {
    fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    fn into_text(self) -> String {
        match self {
            Self::Text(text) => text.into_owned(),
            Self::Null => String::new(),
            Self::Boolean(value) => value.to_string(),
            Self::Integer(number) => number.to_string(),
            Self::Real(number) => number.to_string(),
            Self::Nested(json) => json.to_string(),
        }
    }

    fn as_integer(&self) -> Option<i64> {
        match self {
            Self::Integer(number) => Some(*number),
            Self::Real(number) => (number.fract() == 0.0).then_some(*number as i64),
            Self::Text(text) => text.parse().ok(),
            Self::Boolean(value) => Some(i64::from(*value)),
            Self::Null | Self::Nested(_) => None,
        }
    }

    fn as_real(&self) -> Option<f64> {
        match self {
            Self::Integer(number) => Some(*number as f64),
            Self::Real(number) => Some(*number),
            Self::Text(text) => text.parse().ok(),
            Self::Null | Self::Boolean(_) | Self::Nested(_) => None,
        }
    }

    fn as_boolean(&self) -> Option<bool> {
        match self {
            Self::Boolean(value) => Some(*value),
            Self::Integer(number) => Some(*number != 0),
            Self::Text(text) => text.parse().ok(),
            Self::Null | Self::Real(_) | Self::Nested(_) => None,
        }
    }

    pub(crate) fn as_date(&self) -> Option<Moment> {
        match self {
            Self::Text(text) => text.parse().ok(),
            Self::Integer(_) | Self::Real(_) => self.as_integer().map(Moment::from_unix_millis),
            Self::Null | Self::Boolean(_) | Self::Nested(_) => None,
        }
    }

    fn as_bytes(&self) -> Option<Vec<u8>> {
        match self {
            Self::Text(text) => base64::decode(text),
            _ => None,
        }
    }
}

pub(crate) fn read(found: Found<'_>, column: &ColumnSchema) -> Result<Value, String> {
    if found.is_null() {
        return if column.is_nullable {
            Ok(Value::Null)
        } else {
            Err(format!(
                "`{}` is `null`, and only an `Option` takes that",
                column.name
            ))
        };
    }
    let value = match column.kind {
        ColumnKind::Text => return Ok(Value::Text(found.into_text())),
        ColumnKind::Integer => found.as_integer().map(Value::Integer),
        ColumnKind::Real => found.as_real().map(Value::Real),
        ColumnKind::Boolean => found.as_boolean().map(Value::from),
        ColumnKind::DateTime => found.as_date().map(Value::from),
        ColumnKind::Blob => found.as_bytes().map(Value::Blob),
    };
    value.ok_or_else(|| format!("`{}` cannot be `{}`", column.name, found.into_text()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn found(json: &Json) -> Found<'_> {
        match json {
            Json::Null => Found::Null,
            Json::Bool(value) => Found::Boolean(*value),
            Json::String(text) => Found::Text(text.as_str().into()),
            Json::Number(number) => match number.as_i64() {
                Some(number) => Found::Integer(number),
                None => Found::Real(number.as_f64().expect("a number")),
            },
            nested => Found::Nested(nested.clone()),
        }
    }

    fn column(kind: ColumnKind, is_nullable: bool) -> ColumnSchema {
        ColumnSchema {
            name: "size",
            kind,
            is_nullable,
            default: None,
            zero: None,
        }
    }

    fn read_as(json: &Json, kind: ColumnKind) -> Result<Value, String> {
        read(found(json), &column(kind, false))
    }

    #[test]
    fn each_kind_of_column_reads_what_servers_write_for_it() {
        let moment = Value::from("2026-12-31T10:00:00.250Z");
        let cases = [
            (json!("Milk"), ColumnKind::Text, "Milk".into()),
            (json!(17), ColumnKind::Text, "17".into()),
            (json!(["a"]), ColumnKind::Text, "[\"a\"]".into()),
            (json!(17), ColumnKind::Integer, 17.into()),
            (json!(17.0), ColumnKind::Integer, 17.into()),
            (json!("17"), ColumnKind::Integer, 17.into()),
            (json!("0.5"), ColumnKind::Real, 0.5.into()),
            (json!(true), ColumnKind::Boolean, true.into()),
            (json!(0), ColumnKind::Boolean, false.into()),
            (
                json!(1_798_711_200_250_i64),
                ColumnKind::DateTime,
                moment.clone(),
            ),
            (
                json!("2026-12-31T07:00:00.250-03:00"),
                ColumnKind::DateTime,
                moment,
            ),
            (json!("AAE="), ColumnKind::Blob, vec![0, 1].into()),
        ];
        for (json, kind, expected) in cases {
            assert_eq!(read_as(&json, kind), Ok(expected), "{json} as {kind:?}");
        }
    }

    #[test]
    fn what_does_not_fit_says_why() {
        let error = read_as(&json!("a lot"), ColumnKind::Integer);
        assert_eq!(error, Err("`size` cannot be `a lot`".into()));
        let error = read_as(&json!(null), ColumnKind::Integer);
        assert_eq!(
            error,
            Err("`size` is `null`, and only an `Option` takes that".into())
        );
        let null = read(Found::Null, &column(ColumnKind::Integer, true));
        assert_eq!(null, Ok(Value::Null));
    }

    #[test]
    fn values_are_written_as_the_server_wants_them() {
        let date = Value::from("2026-12-31T10:00:00.250Z");
        let write = |value, kind, dates| to_json(&value, kind, dates);
        let millis = write(date.clone(), ColumnKind::DateTime, Dates::Millis);
        assert_eq!(millis, json!(1_798_711_200_250_i64));
        let text = write(date, ColumnKind::DateTime, Dates::Text);
        assert_eq!(text, json!("2026-12-31T10:00:00.250Z"));
        let done = write(1.into(), ColumnKind::Boolean, Dates::Millis);
        assert_eq!(done, json!(true));
        let bytes = write(vec![0_u8, 1].into(), ColumnKind::Blob, Dates::Millis);
        assert_eq!(bytes, json!("AAE="));
    }
}
