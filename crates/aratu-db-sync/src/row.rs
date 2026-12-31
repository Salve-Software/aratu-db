//! The rows that go to a server and come from it, as plain values. Columns are known by their position in the table.

use aratu::Moment;
use aratu_db_core::{ALL_COLUMNS, column_bit};
use aratu_db_engine::Value;

/// A row as a server has it. A column that it does not know is left out.
#[derive(Clone, Debug, PartialEq)]
pub struct ServerRow {
    pub key: Value,
    pub values: Vec<(usize, Value)>,
}

/// What a server tells of a row.
#[derive(Clone, Debug, PartialEq)]
pub enum Fetched {
    Saved(ServerRow),
    Deleted {
        key: Value,
        at: Option<Moment>,
    },
    /// A row that does not fit into the table, with what the server sent and the reason.
    Unreadable {
        row: String,
        reason: String,
    },
}

/// Some of the rows that changed, in the order of the server.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub rows: Vec<Fetched>,
    /// Where the next page begins. It is kept, and may be used in days.
    pub cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Insert,
    Update,
    Delete,
}

/// A change for the server. A deletion has no values.
#[derive(Clone, Debug, PartialEq)]
pub struct Outgoing {
    pub change: Change,
    pub key: Value,
    pub values: Vec<Value>,
    /// The same text each time that this insert is sent, for a server that knows it by the `Idempotency-Key`.
    pub id: String,
    pub(crate) table: usize,
    pub(crate) position: i64,
    pub(crate) version: i64,
    pub(crate) first_version: i64,
    pub(crate) columns: i64,
    pub(crate) was_sent: bool,
    pub(crate) held_back_columns: Vec<usize>,
}

impl Outgoing {
    /// Returns whether a column changed, by its place among those that sync.
    pub fn has_changed(&self, place: usize) -> bool {
        self.columns == ALL_COLUMNS || self.columns & column_bit(place) != 0
    }

    /// Returns whether it was sent before, and no answer came.
    pub fn is_repeated(&self) -> bool {
        self.was_sent
    }
}

pub(crate) fn key_as_text(key: &Value) -> String {
    match key {
        Value::Text(text) => text.clone(),
        Value::Integer(number) => number.to_string(),
        Value::Real(number) => number.to_string(),
        Value::Null | Value::Blob(_) => String::new(),
    }
}
