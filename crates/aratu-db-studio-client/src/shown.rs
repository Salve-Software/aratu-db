//! A row as the Studio shows it.

use std::fmt;

use aratu_db_engine::Value;
use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value as Json;

// JavaScript has no exact numbers past this one.
const HIGHEST_OF_JAVASCRIPT: u64 = 1 << 53;
const LONGEST_BYTES: usize = 32;

#[derive(Debug, PartialEq)]
pub(crate) struct ShownRow(pub(crate) Vec<(String, Json)>);

struct Columns;

impl ShownRow {
    pub(crate) fn get(&self, name: &str) -> Option<&Json> {
        let mut columns = self.0.iter();
        let column = columns.find(|(known, _)| known == name);
        column.map(|(_, value)| value)
    }

    pub(crate) fn text(&self, name: &str) -> &str {
        self.get(name).and_then(Json::as_str).unwrap_or_default()
    }
}

impl<'de> Visitor<'de> for Columns {
    type Value = ShownRow;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a row")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut columns: A) -> Result<ShownRow, A::Error> {
        let mut shown = Vec::new();
        while let Some((name, value)) = columns.next_entry::<String, Value>()? {
            shown.push((name, as_shown(value)));
        }
        Ok(ShownRow(shown))
    }
}

impl<'de> Deserialize<'de> for ShownRow {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(Columns)
    }
}

impl Serialize for ShownRow {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, value) in &self.0 {
            map.serialize_entry(name, value)?;
        }
        map.end()
    }
}

fn as_shown(value: Value) -> Json {
    match value {
        Value::Null => Json::Null,
        Value::Integer(number) if number.unsigned_abs() > HIGHEST_OF_JAVASCRIPT => {
            number.to_string().into()
        }
        Value::Integer(number) => number.into(),
        Value::Real(number) => number.into(),
        Value::Text(text) => text.into(),
        Value::Blob(bytes) if bytes.len() > LONGEST_BYTES => {
            format!("{} bytes", bytes.len()).into()
        }
        Value::Blob(bytes) => {
            let hex: Vec<_> = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            format!("x'{}'", hex.concat()).into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_shown_as_the_page_can_show_it() {
        let cases = [
            (Value::Null, "null"),
            (Value::Integer(7), "7"),
            (Value::Integer(-(1 << 60)), "\"-1152921504606846976\""),
            (Value::Real(1.5), "1.5"),
            (Value::Text("Milk".into()), "\"Milk\""),
            (Value::Blob(vec![1, 255]), "\"x'01ff'\""),
            (Value::Blob(vec![0; 2_048]), "\"2048 bytes\""),
        ];
        for (value, shown) in cases {
            assert_eq!(as_shown(value).to_string(), shown);
        }
    }

    #[test]
    fn the_columns_keep_their_order() {
        let row = ShownRow(vec![("b".into(), 1.into()), ("a".into(), Json::Null)]);
        let written = serde_json::to_string(&row);
        assert_eq!(written.expect("a row"), r#"{"b":1,"a":null}"#);
    }
}
