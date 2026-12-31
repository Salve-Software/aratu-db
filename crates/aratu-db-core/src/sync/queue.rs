//! The queue has one entry for each row that the server does not know as it is.

use crate::quote::{quoted, text};
use crate::schema::TableSchema;

/// The table with the changes that wait for the server. It is in the file of the app, so they outlive the app.
pub const QUEUE: &str = "_aratu_db_queue";

/// The table of the changes. `version` is another number after each write of the row, `sent` the one that a server got without an
/// answer so far, `columns` a bit for each that changed, and `base` the date of the version of the server that was changed.
pub const CREATE_QUEUE: &str = "CREATE TABLE IF NOT EXISTS _aratu_db_queue (\
    position INTEGER PRIMARY KEY, table_name TEXT NOT NULL, row_key NOT NULL, change TEXT NOT NULL, \
    columns INTEGER NOT NULL, version INTEGER NOT NULL DEFAULT 2, sent INTEGER, sent_at INTEGER, error TEXT, \
    attempts INTEGER NOT NULL DEFAULT 0, tried_at INTEGER, base, UNIQUE (table_name, row_key))";

/// All columns of a row, as the bits of an entry.
pub const ALL_COLUMNS: i64 = -1;

const LAST_BIT: usize = 62;

/// What the server has to be told. A row that was made and deleted before anything was sent is `Absent` from both sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueuedChange {
    Insert,
    Update,
    Delete,
    Absent,
}

// The names are equally long, and a version begins with 2, as SQLite stores a 1 without a byte. So an entry that changes keeps
// its size, and SQLite does not have to split the full pages of the queue.
impl QueuedChange {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Insert => "insert",
            Self::Update => "update",
            Self::Delete => "delete",
            Self::Absent => "absent",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let all = [Self::Insert, Self::Update, Self::Delete, Self::Absent];
        all.into_iter().find(|change| change.name() == name)
    }
}

/// Returns the bit of a column. Those after the 62nd share the last one.
pub const fn column_bit(index: usize) -> i64 {
    1 << if index < LAST_BIT { index } else { LAST_BIT }
}

/// Returns the statement that puts each row of a table into the queue, as when it begins to sync.
pub fn queue_all_rows(table: &TableSchema) -> String {
    let (name, key) = (quoted(table.name), quoted(table.primary_key));
    let name_as_text = text(table.name);
    format!(
        "INSERT INTO {QUEUE} (table_name, row_key, change, columns) \
         SELECT {name_as_text}, {key}, 'insert', {ALL_COLUMNS} FROM {name} WHERE deleted_at IS NULL \
         ON CONFLICT DO NOTHING"
    )
}
