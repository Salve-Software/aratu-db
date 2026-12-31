//! Reads the fields of a row straight into the values of its columns.

use std::borrow::Cow;
use std::fmt;

use aratu::Moment;
use aratu_db_engine::Value;
use serde::de::value::{MapAccessDeserializer, SeqAccessDeserializer};
use serde::de::{
    Deserialize, DeserializeSeed, Deserializer, Error, IgnoredAny, MapAccess, SeqAccess, Visitor,
};
use serde_json::Value as Json;

use super::Reader;
use crate::json::{Found, read};
use crate::row::{Fetched, ServerRow};

pub(super) enum Field {
    Key,
    Column(usize, usize),
    Other,
}

#[derive(Debug, Default)]
pub(super) struct Fields {
    pub(super) key: Option<Value>,
    pub(super) values: Vec<(usize, Value)>,
    pub(super) is_deleted: bool,
    pub(super) deleted_at: Option<Moment>,
    pub(super) changed_at: Option<Moment>,
    pub(super) problem: Option<String>,
}

impl Fields {
    pub(super) fn into_row(self) -> Option<Fetched> {
        let key = self.key?;
        if self.is_deleted {
            let at = self.deleted_at;
            return Some(Fetched::Deleted { key, at });
        }
        let values = self.values;
        let row = Fetched::Saved(ServerRow { key, values });
        self.problem.is_none().then_some(row)
    }
}

pub(super) struct ListSeed<'r>(pub(super) &'r Reader);

impl<'de> DeserializeSeed<'de> for ListSeed<'_> {
    type Value = Vec<Fields>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Vec<Fields>, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for ListSeed<'_> {
    type Value = Vec<Fields>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of rows")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Vec<Fields>, A::Error> {
        let mut rows = Vec::new();
        while let Some(row) = list.next_element_seed(RowSeed(self.0))? {
            rows.push(row);
        }
        Ok(rows)
    }
}

pub(super) struct RowSeed<'r>(pub(super) &'r Reader);

impl<'de> DeserializeSeed<'de> for RowSeed<'_> {
    type Value = Fields;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Fields, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for RowSeed<'_> {
    type Value = Fields;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a row")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Fields, A::Error> {
        let Self(reader) = self;
        let mut fields = Fields {
            values: Vec::with_capacity(reader.columns.len()),
            ..Fields::default()
        };
        let mut guess = 0;
        while let Some(Text(name)) = map.next_key()? {
            let field = reader.field(&name, guess);
            let is_changed_at = *name == *reader.changed_at;
            let is_deleted_at = *name == *reader.deleted_at;
            if matches!(field, Field::Other) && !is_changed_at && !is_deleted_at {
                map.next_value::<IgnoredAny>()?;
                continue;
            }
            let Any(found) = map.next_value()?;
            if is_changed_at {
                fields.changed_at = found.as_date();
            }
            if is_deleted_at {
                fields.is_deleted = !matches!(found, Found::Null);
                fields.deleted_at = found.as_date();
            }
            let column = match field {
                Field::Key => reader.key,
                Field::Column(column, next) => {
                    guess = next;
                    column
                }
                Field::Other => continue,
            };
            match read(found, &reader.table.columns[column]) {
                Ok(key) if column == reader.key => fields.key = Some(key),
                Ok(value) => fields.values.push((column, value)),
                Err(problem) => fields.problem = Some(fields.problem.unwrap_or(problem)),
            }
        }
        Ok(fields)
    }
}

struct Text<'de>(Cow<'de, str>);

impl<'de> Deserialize<'de> for Text<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match Any::deserialize(deserializer)?.0 {
            Found::Text(text) => Ok(Self(text)),
            _ => Err(D::Error::custom("a name is a text")),
        }
    }
}

struct Any<'de>(Found<'de>);

impl<'de> Deserialize<'de> for Any<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(AnyVisitor).map(Self)
    }
}

struct AnyVisitor;

impl<'de> Visitor<'de> for AnyVisitor {
    type Value = Found<'de>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value")
    }

    fn visit_unit<E: Error>(self) -> Result<Found<'de>, E> {
        Ok(Found::Null)
    }

    fn visit_bool<E: Error>(self, value: bool) -> Result<Found<'de>, E> {
        Ok(Found::Boolean(value))
    }

    fn visit_i64<E: Error>(self, number: i64) -> Result<Found<'de>, E> {
        Ok(Found::Integer(number))
    }

    fn visit_u64<E: Error>(self, number: u64) -> Result<Found<'de>, E> {
        Ok(i64::try_from(number).map_or(Found::Real(number as f64), Found::Integer))
    }

    fn visit_f64<E: Error>(self, number: f64) -> Result<Found<'de>, E> {
        Ok(Found::Real(number))
    }

    fn visit_borrowed_str<E: Error>(self, text: &'de str) -> Result<Found<'de>, E> {
        Ok(Found::Text(Cow::Borrowed(text)))
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<Found<'de>, E> {
        Ok(Found::Text(Cow::Owned(text.to_owned())))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, list: A) -> Result<Found<'de>, A::Error> {
        Json::deserialize(SeqAccessDeserializer::new(list)).map(Found::Nested)
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Found<'de>, A::Error> {
        Json::deserialize(MapAccessDeserializer::new(map)).map(Found::Nested)
    }
}
