//! The lists that `in_array` accepts. Each is sent to SQLite as one parameter, a JSON array.

use aratu_db_engine::Value;
use serde::Serialize;
use serde::ser::{SerializeSeq, Serializer};

use super::Operand;
use crate::Listed;
use crate::marker::{ByReference, ByValue};

/// A list for `in_array`: a `Vec` or an array.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a list of `{V}`",
    label = "expected a list of `{V}`"
)]
pub trait IntoList<V, Marker> {
    #[doc(hidden)]
    fn into_list(self) -> Operand;
}

impl<V: Listed, I: IntoIterator<Item = V>> IntoList<V, ByValue> for I {
    fn into_list(self) -> Operand {
        Operand::fixed(json_array(self))
    }
}

impl<'a, I: IntoIterator<Item = &'a str>> IntoList<String, ByReference> for I {
    fn into_list(self) -> Operand {
        Operand::fixed(json_array(self.into_iter().map(str::to_owned)))
    }
}

struct Json(Value);

impl Serialize for Json {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match &self.0 {
            Value::Integer(number) => serializer.serialize_i64(*number),
            Value::Real(number) => serializer.serialize_f64(*number),
            Value::Text(text) => serializer.serialize_str(text),
            Value::Null | Value::Blob(_) => serializer.serialize_unit(),
        }
    }
}

fn json_array<V: Listed>(values: impl IntoIterator<Item = V>) -> Value {
    let mut json = Vec::new();
    let mut serializer = serde_json::Serializer::new(&mut json);
    let written = serializer.serialize_seq(None).and_then(|mut array| {
        for value in values {
            array.serialize_element(&Json(value.into_value()))?;
        }
        array.end()
    });
    let json = written.ok().and_then(|()| String::from_utf8(json).ok());
    Value::Text(json.unwrap_or_else(|| "[]".to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_keep_their_type_in_the_json_array() {
        assert_eq!(json_array([1_i64, -2]), Value::from("[1,-2]"));
        assert_eq!(json_array([1.5]), Value::from("[1.5]"));
        assert_eq!(json_array([true]), Value::from("[1]"));
        let text = json_array(["a \"b\"".to_owned()]);
        assert_eq!(text, Value::from(r#"["a \"b\""]"#));
        assert_eq!(json_array(Vec::<String>::new()), Value::from("[]"));
    }
}
