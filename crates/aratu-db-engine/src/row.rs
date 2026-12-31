//! Reads a row into a type of the app, with `serde`.

use rusqlite::Row;
use rusqlite::types::ValueRef;
use serde::Deserialize;
use serde::de::value::SeqDeserializer;
use serde::de::{
    self, DeserializeOwned, DeserializeSeed, Expected, IntoDeserializer, MapAccess, SeqAccess,
    Unexpected, Visitor,
};
use serde::forward_to_deserialize_any;

use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Columns {
    ByName,
    InOrder,
}

pub(crate) fn read<T: DeserializeOwned>(row: &Row<'_>, columns: Columns) -> Result<T, Error> {
    T::deserialize(RowReader { row, columns })
}

impl de::Error for Error {
    fn custom<T: std::fmt::Display>(message: T) -> Self {
        Self::Row(message.to_string())
    }

    fn invalid_type(found: Unexpected<'_>, expected: &dyn Expected) -> Self {
        Self::Row(match found {
            Unexpected::Unit => format!("NULL is not {expected}, and an `Option` takes both"),
            found => format!("{found} is not {expected}"),
        })
    }

    fn missing_field(name: &'static str) -> Self {
        Self::Row(format!("the query has no column `{name}`"))
    }
}

#[derive(Clone, Copy)]
struct RowReader<'de> {
    row: &'de Row<'de>,
    columns: Columns,
}

impl<'de> RowReader<'de> {
    fn column(self, index: usize) -> Result<ColumnReader<'de>, Error> {
        Ok(ColumnReader(self.row.get_ref(index)?))
    }

    fn of_column(self, index: usize, error: &Error) -> Error {
        let name = self.row.as_ref().column_name(index).unwrap_or_default();
        let reason = match error {
            Error::Row(reason) => reason.clone(),
            other => other.to_string(),
        };
        Error::Row(format!("column `{name}`: {reason}"))
    }

    fn all_columns(self) -> ColumnsReader<'de> {
        ColumnsReader {
            row: self,
            next: 0,
            count: self.row.as_ref().column_count(),
        }
    }
}

macro_rules! forward_to_first_column {
    ($($method:ident)*) => {
        $(fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            let read = self.column(0)?.$method(visitor);
            read.map_err(|error| self.of_column(0, &error))
        })*
    };
}

impl<'de> de::Deserializer<'de> for RowReader<'de> {
    type Error = Error;

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_map(self.all_columns())
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        match self.columns {
            Columns::ByName => visitor.visit_map(self.all_columns()),
            Columns::InOrder => visitor.visit_seq(self.all_columns()),
        }
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        visitor.visit_seq(self.all_columns())
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        _length: usize,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_seq(self.all_columns())
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _length: usize,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_seq(self.all_columns())
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.column(0)?.deserialize_enum(name, variants, visitor)
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_unit()
    }

    forward_to_first_column! {
        deserialize_any deserialize_bool deserialize_i8 deserialize_i16 deserialize_i32
        deserialize_i64 deserialize_i128 deserialize_u8 deserialize_u16 deserialize_u32
        deserialize_u64 deserialize_u128 deserialize_f32 deserialize_f64 deserialize_char
        deserialize_str deserialize_string deserialize_bytes deserialize_byte_buf
        deserialize_option deserialize_unit deserialize_identifier deserialize_ignored_any
    }
}

struct ColumnsReader<'de> {
    row: RowReader<'de>,
    next: usize,
    count: usize,
}

impl<'de> ColumnsReader<'de> {
    fn read<T: DeserializeSeed<'de>>(&mut self, seed: T) -> Result<T::Value, Error> {
        let index = self.next;
        self.next += 1;
        let read = seed.deserialize(self.row.column(index)?);
        read.map_err(|error| self.row.of_column(index, &error))
    }
}

impl<'de> SeqAccess<'de> for ColumnsReader<'de> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Error> {
        if self.next == self.count {
            return Ok(None);
        }
        self.read(seed).map(Some)
    }
}

impl<'de> MapAccess<'de> for ColumnsReader<'de> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Error> {
        if self.next == self.count {
            return Ok(None);
        }
        let name = self.row.row.as_ref().column_name(self.next)?;
        seed.deserialize(name.into_deserializer()).map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        self.read(seed)
    }
}

struct ColumnReader<'de>(ValueRef<'de>);

macro_rules! read_json {
    ($self:ident, $visitor:ident, $method:ident $(, $argument:expr)*) => {
        match $self.0 {
            ValueRef::Text(json) => serde_json::Deserializer::from_slice(json)
                .$method($($argument,)* $visitor)
                .map_err(|error| Error::Row(format!("invalid JSON: {error}"))),
            _ => $self.deserialize_any($visitor),
        }
    };
}

impl<'de> de::Deserializer<'de> for ColumnReader<'de> {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.0 {
            ValueRef::Null => visitor.visit_unit(),
            ValueRef::Integer(number) => visitor.visit_i64(number),
            ValueRef::Real(number) => visitor.visit_f64(number),
            ValueRef::Text(text) => match str::from_utf8(text) {
                Ok(text) => visitor.visit_borrowed_str(text),
                Err(error) => Err(Error::Row(error.to_string())),
            },
            ValueRef::Blob(bytes) => visitor.visit_borrowed_bytes(bytes),
        }
    }

    fn deserialize_bool<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.0 {
            ValueRef::Integer(number) => visitor.visit_bool(number != 0),
            _ => self.deserialize_any(visitor),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.0 {
            ValueRef::Null => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        let name = String::deserialize(self)?;
        visitor.visit_enum(name.into_deserializer())
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if let ValueRef::Blob(bytes) = self.0 {
            return visitor.visit_seq(SeqDeserializer::new(bytes.iter().copied()));
        }
        read_json!(self, visitor, deserialize_seq)
    }

    fn deserialize_tuple<V: Visitor<'de>>(
        self,
        length: usize,
        visitor: V,
    ) -> Result<V::Value, Error> {
        read_json!(self, visitor, deserialize_tuple, length)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        read_json!(self, visitor, deserialize_map)
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        read_json!(self, visitor, deserialize_struct, name, fields)
    }

    forward_to_deserialize_any! {
        i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf unit
        unit_struct tuple_struct identifier ignored_any
    }
}
