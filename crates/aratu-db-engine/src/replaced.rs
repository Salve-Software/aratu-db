//! Values that were replaced by others, as the key of a row by that of a server. SQL writes `?@2` for a parameter that has to be the
//! value that counts now in the group 2, and `?@2[]` for a JSON array of such values. SQLite only sees a `?`, and gets that value.

pub(crate) mod asks;

use std::borrow::Cow;
use std::collections::HashMap;

use foldhash::quality::FixedState;
use rusqlite::Connection;
use serde_json::Value as Json;

use crate::{Error, Params, Value};
use asks::Asks;

#[derive(Debug, Default)]
struct Group {
    is_itself: String,
    numbers: HashMap<i64, Value, FixedState>,
    texts: HashMap<String, Value, FixedState>,
}

#[derive(Debug)]
struct Undo {
    group: usize,
    old: Value,
    before: Option<Value>,
}

#[derive(Default)]
pub(crate) struct Replaced {
    groups: Vec<Group>,
    undo: Vec<Undo>,
}

impl Group {
    fn is_empty(&self) -> bool {
        self.numbers.is_empty() && self.texts.is_empty()
    }

    fn get(&self, value: &Value) -> Option<&Value> {
        match value {
            Value::Integer(number) => self.numbers.get(number),
            Value::Text(text) => self.texts.get(text),
            Value::Null | Value::Real(_) | Value::Blob(_) => None,
        }
    }

    fn set(&mut self, old: &Value, new: Option<Value>) -> Option<Value> {
        match (old, new) {
            (Value::Integer(old), Some(new)) => self.numbers.insert(*old, new),
            (Value::Integer(old), None) => self.numbers.remove(old),
            (Value::Text(old), Some(new)) => self.texts.insert(old.clone(), new),
            (Value::Text(old), None) => self.texts.remove(old),
            (Value::Null | Value::Real(_) | Value::Blob(_), _) => None,
        }
    }

    fn current(&self, connection: &Connection, value: &Value) -> Result<Option<Value>, Error> {
        let Some(new) = self.get(value) else {
            return Ok(None);
        };
        let is_itself = connection
            .prepare_cached(&self.is_itself)?
            .exists([value])?;
        Ok((!is_itself).then(|| new.clone()))
    }

    fn current_list(&self, connection: &Connection, list: &Value) -> Result<Option<Value>, Error> {
        let Value::Text(list) = list else {
            return Ok(None);
        };
        let mut values: Vec<Json> = serde_json::from_str(list).unwrap_or_default();
        let mut has_new = false;
        for value in &mut values {
            let old = match &*value {
                Json::Number(number) => number.as_i64().map(Value::Integer),
                Json::String(text) => Some(Value::Text(text.clone())),
                _ => None,
            };
            let Some(old) = old else {
                continue;
            };
            match self.current(connection, &old)? {
                Some(Value::Integer(new)) => *value = new.into(),
                Some(Value::Text(new)) => *value = new.into(),
                _ => continue,
            }
            has_new = true;
        }
        Ok(has_new.then(|| Value::Text(Json::from(values).to_string())))
    }
}

impl Replaced {
    pub(crate) fn follow(&mut self, is_itself: Vec<String>) {
        let groups = is_itself.into_iter().map(|is_itself| Group {
            is_itself,
            ..Group::default()
        });
        self.groups = groups.collect();
    }

    pub(crate) fn current(
        &self,
        connection: &Connection,
        group: usize,
        value: Value,
    ) -> Result<Value, Error> {
        let Some(group) = self.groups.get(group) else {
            return Ok(value);
        };
        Ok(group.current(connection, &value)?.unwrap_or(value))
    }

    pub(crate) fn in_params<'a>(
        &self,
        connection: &Connection,
        asks: &Asks,
        params: &'a Params,
    ) -> Result<Cow<'a, Params>, Error> {
        let mut current = Cow::Borrowed(params);
        for place in &asks.places {
            let group = self.groups.get(place.group);
            let group = group.filter(|group| !group.is_empty());
            let Some((group, value)) = group.zip(params.0.get(place.param)) else {
                continue;
            };
            let new = if place.is_list {
                group.current_list(connection, value)?
            } else {
                group.current(connection, value)?
            };
            if let Some(new) = new {
                current.to_mut().0[place.param] = new;
            }
        }
        Ok(current)
    }

    pub(crate) fn set(&mut self, group: usize, old: Value, new: Value) {
        if let Some(known) = self.groups.get_mut(group) {
            let before = known.set(&old, Some(new));
            self.undo.push(Undo { group, old, before });
        }
    }

    pub(crate) fn forget(&mut self) {
        for (group, known) in self.groups.iter_mut().enumerate() {
            let numbers = known.numbers.drain();
            let numbers = numbers.map(|(old, new)| (Value::Integer(old), new));
            let texts = known.texts.drain();
            let texts = texts.map(|(old, new)| (Value::Text(old), new));
            self.undo
                .extend(numbers.chain(texts).map(|(old, new)| Undo {
                    group,
                    old,
                    before: Some(new),
                }));
        }
    }

    pub(crate) fn keep(&mut self) {
        self.undo.clear();
    }

    pub(crate) fn undo(&mut self) {
        for Undo { group, old, before } in self.undo.drain(..).rev() {
            self.groups[group].set(&old, before);
        }
    }
}
