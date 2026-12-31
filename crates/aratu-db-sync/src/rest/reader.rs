//! Reads the rows of an answer.

mod fields;

use aratu::Moment;
use aratu_db_core::TableSchema;
use serde::Deserialize;
use serde::de::DeserializeSeed;
use serde_json::Value as Json;
use serde_json::value::RawValue;

use crate::SyncError;
use crate::json::Dates;
use crate::row::{Fetched, ServerRow};
use fields::{Field, Fields, ListSeed, RowSeed};

#[derive(Clone, Debug)]
pub(super) struct Reader {
    pub(super) table: &'static TableSchema,
    pub(super) key: usize,
    pub(super) columns: Vec<usize>,
    pub(super) dates: Dates,
    pub(super) changed_at: String,
    deleted_at: String,
    names: Vec<String>,
    list: Vec<String>,
    row: Vec<String>,
}

#[derive(Debug)]
pub(super) struct Listed {
    pub(super) rows: Vec<Fetched>,
    pub(super) count: usize,
    pub(super) newest: Option<Moment>,
}

impl Reader {
    pub(super) fn new(table: &'static TableSchema) -> Self {
        let columns = table.columns.iter();
        let mut keys = columns.clone();
        let key = keys.position(|column| column.name == table.primary_key);
        Self {
            table,
            key: key.unwrap_or_default(),
            columns: Vec::new(),
            dates: Dates::default(),
            changed_at: "updatedAt".to_owned(),
            deleted_at: "deletedAt".to_owned(),
            names: columns.map(|column| camel_case(column.name)).collect(),
            list: Vec::new(),
            row: Vec::new(),
        }
    }

    pub(super) fn use_snake_case(&mut self) {
        let columns = self.table.columns.iter();
        self.names = columns.map(|column| column.name.to_owned()).collect();
        self.set_dates("updated_at", "deleted_at");
    }

    pub(super) fn set_dates(&mut self, changed_at: &str, deleted_at: &str) {
        changed_at.clone_into(&mut self.changed_at);
        deleted_at.clone_into(&mut self.deleted_at);
    }

    pub(super) fn rename(&mut self, column: &str, name: &str) {
        let mut columns = self.table.columns.iter();
        if let Some(place) = columns.position(|known| known.name == column) {
            name.clone_into(&mut self.names[place]);
        }
    }

    pub(super) fn look_in(&mut self, list: &str, row: &str) {
        self.list = path(list);
        self.row = path(row);
    }

    pub(super) fn name_of(&self, column: usize) -> &str {
        &self.names[column]
    }

    pub(super) fn write_date(&self, date: Moment) -> String {
        match self.dates.write(date) {
            Json::String(text) => text,
            other => other.to_string(),
        }
    }

    pub(super) fn rows(&self, bytes: &[u8]) -> Result<Listed, SyncError> {
        let list = inside(bytes, &self.list)?;
        if let Some(rows) = self.rows_that_fit(list) {
            return Ok(rows);
        }
        let list: Vec<&RawValue> = serde_json::from_str(list).map_err(unreadable)?;
        let mut newest = None;
        let rows = list.iter().map(|row| {
            let (row, date) = self.row(row.get());
            newest = date.or(newest);
            row
        });
        let rows: Vec<_> = rows.collect();
        Ok(Listed {
            count: rows.len(),
            rows,
            newest,
        })
    }

    // Almost always all rows fit. If one does not, each is read again with its text, which is kept then.
    fn rows_that_fit(&self, list: &str) -> Option<Listed> {
        let mut deserializer = serde_json::Deserializer::from_str(list);
        let all = ListSeed(self).deserialize(&mut deserializer).ok()?;
        deserializer.end().ok()?;
        let mut newest = None;
        let rows = all.into_iter().map(|fields| {
            newest = fields.deleted_at.or(fields.changed_at).or(newest);
            fields.into_row()
        });
        let rows = rows.collect::<Option<Vec<_>>>()?;
        Some(Listed {
            count: rows.len(),
            rows,
            newest,
        })
    }

    pub(super) fn answered_row(&self, bytes: &[u8]) -> Result<Option<ServerRow>, SyncError> {
        if bytes.iter().all(u8::is_ascii_whitespace) {
            return Ok(None);
        }
        let row = inside(bytes, &self.row)?;
        if !row.starts_with('{') {
            return Ok(None);
        }
        let Fields {
            key,
            values,
            problem,
            ..
        } = self.fields(row).map_err(unreadable)?;
        match (key, problem) {
            (None, _) => Ok(None),
            (_, Some(problem)) => Err(SyncError::Answer(problem)),
            (Some(key), None) => Ok(Some(ServerRow { key, values })),
        }
    }

    fn row(&self, text: &str) -> (Fetched, Option<Moment>) {
        let unreadable = |reason: String| Fetched::Unreadable {
            row: text.to_owned(),
            reason,
        };
        let read = match self.fields(text) {
            Ok(read) => read,
            Err(error) => return (unreadable(error.to_string()), None),
        };
        let date = read.deleted_at.or(read.changed_at);
        let row = match (read.key, read.problem) {
            (Some(key), _) if read.is_deleted => Fetched::Deleted {
                key,
                at: read.deleted_at,
            },
            (_, Some(problem)) => unreadable(problem),
            (Some(key), None) => Fetched::Saved(ServerRow {
                key,
                values: read.values,
            }),
            (None, None) => unreadable(format!("there is no `{}`", self.name_of(self.key))),
        };
        (row, date)
    }

    fn fields(&self, text: &str) -> serde_json::Result<Fields> {
        let mut deserializer = serde_json::Deserializer::from_str(text);
        let fields = RowSeed(self).deserialize(&mut deserializer)?;
        deserializer.end().map(|()| fields)
    }

    // Servers write the fields of each row in the same order, so the next one is mostly the one after the last.
    fn field(&self, name: &str, guess: usize) -> Field {
        let next = self.columns.get(guess);
        if let Some(column) = next.filter(|column| self.names[**column] == name) {
            return Field::Column(*column, guess + 1);
        }
        if name == self.names[self.key] {
            return Field::Key;
        }
        let place = self
            .columns
            .iter()
            .position(|column| self.names[*column] == name);
        match place {
            Some(place) => Field::Column(self.columns[place], place + 1),
            None => Field::Other,
        }
    }
}

fn unreadable(error: serde_json::Error) -> SyncError {
    SyncError::Answer(error.to_string())
}

fn path(text: &str) -> Vec<String> {
    let names = text.split('.').filter(|name| !name.is_empty());
    names.map(str::to_owned).collect()
}

#[derive(Deserialize)]
struct Envelope<'a>(#[serde(borrow)] std::collections::HashMap<String, &'a RawValue>);

fn inside<'a>(bytes: &'a [u8], path: &[String]) -> Result<&'a str, SyncError> {
    let text = std::str::from_utf8(bytes);
    let mut text = text.map_err(|error| SyncError::Answer(error.to_string()))?;
    for name in path {
        let Envelope(fields) = serde_json::from_str(text).map_err(unreadable)?;
        let found = fields.get(name.as_str());
        let missing = || SyncError::Answer(format!("there is no `{name}` in it"));
        text = found.ok_or_else(missing)?.get();
    }
    Ok(text)
}

fn camel_case(name: &str) -> String {
    let mut words = name.split('_').filter(|word| !word.is_empty());
    let mut result = words.next().unwrap_or(name).to_owned();
    for word in words {
        let (first, rest) = word.split_at(1);
        result.push_str(&first.to_uppercase());
        result.push_str(rest);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_have_the_names_of_javascript() {
        let cases = [
            ("title", "title"),
            ("is_done", "isDone"),
            ("a_b_c", "aBC"),
            ("size_2", "size2"),
        ];
        for (column, name) in cases {
            assert_eq!(camel_case(column), name);
        }
    }

    #[test]
    fn a_list_is_found_inside_of_an_answer() {
        let answer = br#"{"meta": 1, "data": {"items": [1, 2]}}"#;
        assert_eq!(inside(answer, &path("data.items")), Ok("[1, 2]"));
        assert_eq!(inside(b"[]", &[]), Ok("[]"));
        let error = inside(answer, &path("rows"));
        assert_eq!(
            error,
            Err(SyncError::Answer("there is no `rows` in it".into()))
        );
    }
}
